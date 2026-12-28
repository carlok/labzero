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


def load(paths, games=()):
    parts = [np.fromfile(p, dtype=REC) for p in paths]
    for p in parts:
        p["res"] = 255  # evaluated positions without a game result
    a = np.concatenate(parts + [np.fromfile(p, dtype=REC) for p in games])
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
        w = torch.cat([w, torch.zeros_like(w[:1])])  # last row: empty slot
        hid = [torch.nn.functional.embedding(x, w).sum(1) + b for x in features(f, self.table, self.zones)]
        a = torch.cat(hid, 1).clamp(0, 1).square()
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
    t = [torch.from_numpy(x).to(dev) for x in load(expand(a.train), expand(a.games))]
    vals = {"eval": [torch.from_numpy(x).to(dev) for x in load([a.val])]}
    if a.val_games:
        vals["self-play"] = [torch.from_numpy(x).to(dev) for x in load([], expand(a.val_games))]
    n = len(t[1])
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
        perm = torch.randperm(n, device="cpu")
        for s in range(n // a.batch):
            i = perm[s * a.batch:(s + 1) * a.batch].to(dev)
            p = torch.sigmoid(net(t[0][i], t[2][i], ep >= a.epochs * (1 - a.qat)))
            loss = (p - target(t[1][i], t[3][i])).abs().pow(2.5).mean()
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
