#!/usr/bin/env python3
"""Train labzero's compact evaluation network (format LZC2).

Topology: 768 piece-square inputs per side (mirrored so the own king is always
on files a-d), with one weight set per king zone -> HIDDEN, shared by both
perspectives; squared clipped ReLU; one linear output per piece-count bucket.
In training each zone's weights are a common part plus a zone part, so rare
king positions still learn from all data. All weights start random and are
fitted here; nothing is taken from another engine's network.

The only input is LabZero's own games as `datagen` stores them: `feed`, which reads
them, refuses every other file. `<out>.txt` says which networks played them.

    nnue-train.py --random --hidden 64 --out g0.lzc           the network of generation 0
    nnue-train.py --feed target/release/feed --games g0/*.games --val held/*.games \\
        --hidden 128 --wdl 1 --epochs 20 --out g1.lzc

A training that was stopped goes on where it was when the same command is given again.
"""
import argparse, math, os, struct, time
import numpy as np
import torch
from training_games import Games, fingerprint

REC = np.dtype([("f", "<u2", 32), ("cp", "<i2"), ("n", "u1"), ("res", "u1")])
QA, QB, SCALE, BUCKETS, PAD = 255, 64, 400, 8, 768


def arrays(a):
    return a["f"].astype(np.int16), a["cp"].astype(np.float32), ((a["n"].astype(np.int64) - 2) // 4).clip(0, 7), a["res"].copy()


def zone_table(zones):
    """King square (files a-d after mirroring) -> zone. Same table as nnue.rs."""
    t = np.zeros(64, dtype=np.int64)
    if zones == 4:
        for sq in range(64):
            f, r = min(sq & 7, 7 - (sq & 7)), sq >> 3
            t[sq] = (0 if f < 2 else 1) if r == 0 else 2 if r == 1 else 3
    return t


class Net(torch.nn.Module):
    def __init__(self, hidden, zones=1):
        super().__init__()
        self.zones, self.hidden = zones, hidden
        self.common = torch.nn.Parameter(torch.empty(768, hidden).uniform_(-0.08, 0.08))
        self.zone = torch.nn.Parameter(torch.zeros(zones, 768, hidden)) if zones > 1 else None
        self.bias = torch.nn.Parameter(torch.zeros(hidden))
        self.out = torch.nn.Linear(2 * hidden, BUCKETS)
        self.register_buffer("table", torch.from_numpy(zone_table(zones)), persistent=False)

    def weights(self):
        w = self.common[None] if self.zone is None else self.common[None] + self.zone
        return w.reshape(-1, self.hidden).clamp(-1.98, 1.98)

    def forward(self, f, bucket, rounded=False):
        """`rounded` applies the export rounding but lets gradients through."""
        r = (lambda w, s: w + (torch.round(w * s) / s - w).detach()) if rounded else (lambda w, s: w)
        w, b = r(self.weights(), QA), r(self.bias, QA)
        # A full 0/1 matrix times the weights: more arithmetic than looking up the 32 rows,
        # but a GPU does it almost three times as fast. The last column is the empty slot.
        rows = torch.cat(features(f, self.table, self.zones))
        ones = torch.zeros(len(rows), 768 * self.zones + 1, device=rows.device).scatter_(1, rows, 1.0)
        own, opp = (ones[:, :-1] @ w + b).chunk(2)
        a = torch.cat([own, opp], 1).clamp(0, 1).square()
        return torch.nn.functional.linear(a, r(self.out.weight, QB), self.out.bias).gather(1, bucket[:, None])[:, 0]

    def clip(self):
        with torch.no_grad():
            self.out.weight.clamp_(-1.98, 1.98)


def features(f, table, zones):
    """Row numbers into the weight table for both perspectives."""
    f = f.long()
    real = f != PAD
    # own king: rel colour 0, kind 5 -> 320..383; enemy king: 704..767
    own_k = torch.where((f >= 320) & (f < 384), f - 320, torch.zeros_like(f)).amax(1, keepdim=True)
    opp_k = torch.where((f >= 704) & (f < 768), f - 704, torch.zeros_like(f)).amax(1, keepdim=True)
    own = torch.where((own_k & 7) >= 4, f ^ 7, f)
    flipped = ((f + 384) % 768) ^ 56
    opp = torch.where((opp_k & 7) >= 4, flipped ^ 7, flipped)
    return [torch.where(real, x + 768 * table[k], torch.full_like(x, 768 * zones))
            for x, k in ((own, own_k), (opp, opp_k ^ 56))]


def export(net, path):
    q = lambda t, s: np.round(t.detach().cpu().numpy() * s)
    with open(path, "wb") as fh:
        fh.write(b"LZC2" + struct.pack("<III", net.hidden, BUCKETS, net.zones))
        fh.write(q(net.weights(), QA).astype("<i2").tobytes())
        fh.write(q(net.bias, QA).astype("<i2").tobytes())
        fh.write(q(net.out.weight, QB).astype("<i2").tobytes())
        fh.write(q(net.out.bias, QA * QB).astype("<i4").tobytes())


def save(what, path):
    """Never leaves half a file behind."""
    torch.save(what, path + ".new")
    os.replace(path + ".new", path)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--random", action="store_true", help="write a network of random numbers and stop")
    ap.add_argument("--games", nargs="+", default=[], help="stored games (datagen.rs)")
    ap.add_argument("--val", nargs="+", default=[], help="held-out games")
    ap.add_argument("--feed", default="target/release/feed", help="the program that replays them (feed.rs)")
    ap.add_argument("--threads", type=int, default=4, help="for replaying")
    ap.add_argument("--hidden", type=int, default=256)
    ap.add_argument("--zones", type=int, default=1, choices=[1, 4], help="king zones with their own weights")
    ap.add_argument("--epochs", type=int, default=30)
    ap.add_argument("--batch", type=int, default=16384)
    ap.add_argument("--pool", type=int, default=12_000_000, help="positions shuffled together")
    ap.add_argument("--lr", type=float, default=1.5e-3)
    ap.add_argument("--qat", type=float, default=0.3, help="final share of training with rounded weights")
    ap.add_argument("--wdl", type=float, default=0.3, help="weight of the game's result against the search's score")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--device", help="cuda, mps or cpu; the fastest one here by default")
    ap.add_argument("--save-minutes", type=float, default=5)
    ap.add_argument("--init", help="checkpoint (.pt) to continue from")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    torch.manual_seed(a.seed)
    net = Net(a.hidden, a.zones)
    if a.random:
        export(net, a.out)
        print(f"random network {fingerprint(a.out)}")
        return
    dev = a.device or ("cuda" if torch.cuda.is_available() else "mps" if torch.backends.mps.is_available() else "cpu")
    data, held = (Games(a.feed, p, a.threads, a.pool) for p in (a.games, a.val))
    val = [torch.from_numpy(x).to(dev) for x in arrays(np.frombuffer(next(held.portions(0))[1], dtype=REC)[:600_000])]
    if a.init:
        net.load_state_dict(torch.load(a.init, map_location="cpu"), strict=False)
    net.to(dev)
    opt = torch.optim.AdamW(net.parameters(), lr=a.lr, weight_decay=1e-6)
    steps = a.epochs * data.n // a.batch
    sched = torch.optim.lr_scheduler.LambdaLR(
        opt, lambda s: min(1, (s + 1) / 500) * (0.01 + 0.99 * 0.5 * (1 + math.cos(math.pi * min(1, s / steps)))))

    # Everything that decides the outcome; a stopped training goes on only if it is the same.
    plan = {k: v for k, v in vars(a).items() if k not in ("feed", "threads", "save_minutes", "val", "device")} | {"data": data.sources}
    state, first, portion, rest = a.out + ".state", 0, 0, np.empty(0, dtype=REC)
    if os.path.exists(state):
        was = torch.load(state, map_location="cpu", weights_only=False)
        if was["plan"] != plan:
            raise SystemExit(f"{state} belongs to another training: remove it or choose another --out")
        net.load_state_dict(was["net"])
        opt.load_state_dict(was["opt"])
        sched.load_state_dict(was["sched"])
        first, portion, rest = was["epoch"], was["portion"], was["rest"]
        print(f"goes on in epoch {first + 1}, portion {portion + 1}")

    def target(cp, res):
        return (1 - a.wdl) * torch.sigmoid(cp / SCALE) + a.wdl * res.float() / 2

    print(f"device={dev} positions={data.n} steps={steps}", flush=True)
    saved = time.time()
    for ep in range(first, a.epochs):
        t0, tot, seen = time.time(), 0.0, 0
        for k, new in data.portions(ep + 1, portion):
            part = np.concatenate([rest, np.frombuffer(new, dtype=REC)])
            order = torch.from_numpy(np.random.default_rng([a.seed, ep, k]).permutation(len(part)))
            full = len(part) // a.batch * a.batch
            on_dev = [torch.from_numpy(x).to(dev) for x in arrays(part)]
            for s in range(0, full, a.batch):
                i = order[s:s + a.batch].to(dev)
                f, cp, bucket, res = (x[i] for x in on_dev)
                p = torch.sigmoid(net(f, bucket, ep >= a.epochs * (1 - a.qat)))
                loss = (p - target(cp, res)).abs().pow(2.5).mean()
                opt.zero_grad(set_to_none=True)
                loss.backward()
                opt.step()
                sched.step()
                net.clip()
                if s // a.batch % 50 == 0:
                    tot, seen = tot + loss.item(), seen + 1
            rest = part[order[full:].numpy()]  # goes into the next portion
            if time.time() - saved > 60 * a.save_minutes:
                saved = time.time()
                save({"plan": plan, "net": net.state_dict(), "opt": opt.state_dict(), "sched": sched.state_dict(),
                      "epoch": ep, "portion": k + 1, "rest": rest}, state)
        portion = 0
        with torch.no_grad():
            p = torch.cat([torch.sigmoid(net(val[0][i:i + 50_000], val[2][i:i + 50_000], True)) for i in range(0, len(val[1]), 50_000)])
            # Mean distance, in percent of a point, on held-out positions.
            score, result = (100 * (p - y).abs().mean().item() for y in (torch.sigmoid(val[1] / SCALE), val[3].float() / 2))
        print(f"epoch {ep + 1} train {tot / max(seen, 1):.6f} error: score {score:.3f}% result {result:.3f}% {time.time() - t0:.0f}s", flush=True)
        export(net, a.out)
        save(net.state_dict(), a.out + ".pt")
    with open(a.out + ".txt", "w") as fh:
        print(f"network {fingerprint(a.out)}", *(f"{k} {v}" for k, v in plan.items() if k != "data"),
              "generation, network that played, positions:", *data.sources, sep="\n", file=fh)
    if os.path.exists(state):
        os.remove(state)


if __name__ == "__main__":
    main()
