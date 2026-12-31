#!/usr/bin/env python3
"""Train labzero's compact evaluation network (format LZC2).

Topology: 768 piece-square inputs per side (mirrored so the own king is always
on files a-d), with one weight set per king zone -> HIDDEN, shared by both
perspectives; squared clipped ReLU; one linear output per piece-count bucket.
In training each zone's weights are a common part plus a zone part, so rare
king positions still learn from all data. All weights start random and are
fitted here; nothing is taken from another engine's network.

Input records come from `tools/src/bin/prep.rs`.
"""
import argparse, glob, math, struct, time
import numpy as np
import torch

REC = np.dtype([("f", "<u2", 32), ("cp", "<i2"), ("n", "u1"), ("res", "u1")])
QA, QB, SCALE, BUCKETS, PAD = 255, 64, 400, 8, 768


def arrays(a):
    return a["f"].astype(np.int16), a["cp"].astype(np.float32), ((a["n"].astype(np.int64) - 2) // 4).clip(0, 7), a["res"].copy()


class Data:
    """Training files read in shuffled portions, so that they need not fit in memory."""

    BLOCK = 1 << 17  # consecutive records read together
    POOL = 96  # blocks mixed and shuffled together

    def __init__(self, paths, games):
        self.parts = [(np.memmap(p, dtype=REC, mode="r"), g) for ps, g in ((paths, False), (games, True)) for p in ps]
        self.blocks = [(i, k) for i, (a, _) in enumerate(self.parts) for k in range(0, len(a), self.BLOCK)]
        self.n = sum(len(a) for a, _ in self.parts)

    def read(self, i, k):
        a, is_game = self.parts[i]
        a = np.array(a[k:k + self.BLOCK])
        if not is_game:
            a["res"] = 255  # evaluated position without a game result
        return a

    def batches(self, size, rng, dev):
        order = rng.permutation(len(self.blocks))
        rest = np.empty(0, dtype=REC)
        for p in range(0, len(order), self.POOL):
            a = np.concatenate([rest] + [self.read(*self.blocks[j]) for j in order[p:p + self.POOL]])
            a_order = torch.from_numpy(rng.permutation(len(a)))
            full = len(a) // size * size
            t = [torch.from_numpy(x).to(dev) for x in arrays(a)]
            for s in range(0, full, size):
                i = a_order[s:s + size].to(dev)
                yield [x[i] for x in t]
            rest = a[a_order[full:].numpy()]  # goes into the next portion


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

    def load(self, path):
        """Continue from a checkpoint; one without zones fills the common part."""
        sd = torch.load(path, map_location="cpu")
        if "ft.weight" in sd:
            sd = {"common": sd["ft.weight"].T, "bias": sd["ft.bias"], "out.weight": sd["out.weight"], "out.bias": sd["out.bias"]}
        self.load_state_dict(sd, strict=False)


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


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--train", nargs="*", default=[])
    ap.add_argument("--games", nargs="*", default=[], help="self-play records with results (datagen.rs)")
    ap.add_argument("--val", required=True)
    ap.add_argument("--hidden", type=int, default=256)
    ap.add_argument("--zones", type=int, default=1, choices=[1, 4], help="king zones with their own weights")
    ap.add_argument("--epochs", type=int, default=30)
    ap.add_argument("--batch", type=int, default=16384)
    ap.add_argument("--lr", type=float, default=1.5e-3)
    ap.add_argument("--qat", type=float, default=0.3, help="final share of training with rounded weights")
    ap.add_argument("--val-games", nargs="*", default=[], help="held-out self-play records")
    ap.add_argument("--wdl", type=float, default=0.0, help="weight of the game result (self-play records only)")
    ap.add_argument("--init", help="checkpoint to continue from")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    expand = lambda pats: [p for g in pats for p in sorted(glob.glob(g))]
    dev = "mps" if torch.backends.mps.is_available() else "cpu"
    torch.manual_seed(1)
    data = Data(expand(a.train), expand(a.games))
    rng = np.random.default_rng(1)
    held_out = lambda ps: [torch.from_numpy(x).to(dev) for x in arrays(np.concatenate([np.fromfile(p, dtype=REC) for p in ps]))]
    vals = {"eval": held_out([a.val])}
    if a.val_games:
        vals["self-play"] = held_out(expand(a.val_games))
    n = data.n
    net = Net(a.hidden, a.zones)
    if a.init:
        net.load(a.init)
    net.to(dev)
    opt = torch.optim.AdamW(net.parameters(), lr=a.lr, weight_decay=1e-6)
    steps = a.epochs * (n // a.batch)
    sched = torch.optim.lr_scheduler.LambdaLR(
        opt, lambda s: min(1, (s + 1) / 500) * (0.01 + 0.99 * 0.5 * (1 + math.cos(math.pi * min(1, s / steps)))))

    def target(cp, res):
        y = torch.sigmoid(cp / SCALE)
        return torch.where(res == 255, y, (1 - a.wdl) * y + a.wdl * res.float() / 2)

    print(f"device={dev} positions={n} steps={steps}", flush=True)
    for ep in range(a.epochs):
        t0, tot = time.time(), 0.0
        for s, (f, cp, bucket, res) in enumerate(data.batches(a.batch, rng, dev)):
            p = torch.sigmoid(net(f, bucket, ep >= a.epochs * (1 - a.qat)))
            loss = (p - target(cp, res)).abs().pow(2.5).mean()
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
            sched.step()
            net.clip()
            if s % 50 == 0:
                tot += loss.item()
        report = []
        with torch.no_grad():
            for name, v in vals.items():
                # Mean error in expected score, in percent, on held-out positions.
                m, e = min(len(v[1]), 600_000), 0.0
                for k in range(0, m, 50_000):
                    i = slice(k, k + 50_000)
                    y = torch.sigmoid(net(v[0][i], v[2][i], True))
                    e += (y - torch.sigmoid(v[1][i] / SCALE)).abs().sum().item()
                report.append(f"{name} {100 * e / m:.3f}%")
        print(f"epoch {ep + 1} train {tot / (n // a.batch / 50):.6f} error: {', '.join(report)} {time.time() - t0:.0f}s", flush=True)
        export(net, a.out)
        torch.save(net.state_dict(), a.out + ".pt")


if __name__ == "__main__":
    main()
