"""LabZero's stored games for `nnue-train.py`, as the program `feed` replays them."""
import concurrent.futures
import glob
import subprocess

RECORD = 68  # bytes of one training position, see `labzero_tools::record`


def fingerprint(path):
    """The name `datagen` gives a network in the games it plays (FNV-1a, 64 bits)."""
    h = 0xCBF29CE484222325
    with open(path, "rb") as fh:
        for b in fh.read():
            h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


class Games:
    def __init__(self, feed, patterns, threads, pool):
        """`pool`: positions in one portion."""
        self.feed, self.threads, self.pool = feed, str(threads), pool
        self.paths = [p for g in patterns for p in sorted(glob.glob(g))]
        if not self.paths:
            raise SystemExit(f"no games: {' '.join(patterns)}")
        said = subprocess.run([feed, "count", *self.paths], stdout=subprocess.PIPE, text=True)
        if said.returncode:
            raise SystemExit("feed failed")
        self.sources = said.stdout.splitlines()  # generation, network, positions
        self.n = sum(int(line.split()[2]) for line in self.sources)

    def portions(self, epoch, first=0):
        """(number, bytes) from portion `first` on, each read while the one before is used.
        The epoch's number fixes the order."""
        cmd = [self.feed, "stream", self.threads, str(epoch), str(first * self.pool), *self.paths]
        size = self.pool * RECORD
        with subprocess.Popen(cmd, stdout=subprocess.PIPE) as p, concurrent.futures.ThreadPoolExecutor(1) as ahead:
            coming, k = ahead.submit(p.stdout.read, size), first
            while part := coming.result():
                # A short portion is the last one, or `feed` has failed in the middle of it.
                if len(part) < size and p.wait():
                    break
                coming = ahead.submit(p.stdout.read, size)
                yield k, part
                k += 1
        if p.returncode:
            raise SystemExit("feed failed")
