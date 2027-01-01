import subprocess
import sys
import time

raw = sys.argv[1]
p = subprocess.Popen(
    ["arecord", "-D", "plughw:0,6", "-f", "S16_LE", "-r", "48000",
     "-c", "1", "-t", "raw", "-d", "600", raw],
    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
    stderr=subprocess.PIPE, text=True, errors="replace", bufsize=1,
)
print(f"{time.time():.6f} mono={time.monotonic():.6f} start pid={p.pid}", flush=True)
for line in p.stderr:
    print(f"{time.time():.6f} mono={time.monotonic():.6f} {line.rstrip()}", flush=True)
rc = p.wait()
print(f"{time.time():.6f} mono={time.monotonic():.6f} exit={rc}", flush=True)
