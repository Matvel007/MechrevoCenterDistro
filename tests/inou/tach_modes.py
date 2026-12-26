#!/usr/bin/env python3
"""Collect passive tachometer candidates without writing fan tables."""
import argparse
import errno
import json
import pathlib
import socket
import subprocess
import time


def request(command):
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(2)
        stream.connect("/run/mechrevo/oem.sock")
        stream.sendall((command + "\n").encode())
        return stream.recv(512).decode().strip()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("module", type=pathlib.Path)
    parser.add_argument("--samples", type=int, default=24)
    args = parser.parse_args()
    if pathlib.Path("/sys/module/mechrevo_inou").exists():
        parser.error("mechrevo_inou is already loaded")
    device = next(pathlib.Path("/sys/bus/platform/devices").glob("INOU0000:*"))
    original = request("GET").removeprefix("OK ")
    result = {}
    try:
        for mode in ("power-saver", "balanced", "performance"):
            if request("APPLY " + mode) != "OK " + mode:
                raise RuntimeError("could not select " + mode)
            subprocess.run(["insmod", str(args.module)], check=True)
            samples = []
            unstable = 0
            try:
                for _ in range(args.samples):
                    try:
                        samples.append((device / "tach_sample").read_text().strip())
                    except OSError as error:
                        if error.errno != errno.ENODATA:
                            raise
                        unstable += 1
                    time.sleep(0.15)
            finally:
                subprocess.run(["rmmod", "mechrevo_inou"], check=True)
            result[mode] = {"samples": samples, "unstable_reads": unstable}
    finally:
        if request("GET").removeprefix("OK ") != original:
            if request("APPLY " + original) != "OK " + original:
                raise RuntimeError("could not restore " + original)
    print(json.dumps({"original": original, "result": result}, indent=2))


if __name__ == "__main__":
    main()
