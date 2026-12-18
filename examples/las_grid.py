"""Create a 10-million-point synthetic LAS grid for the streaming benchmark."""
from pathlib import Path
from math import isqrt
import struct
import sys

NX, NY = 10_000, 1_000
COUNT = NX * NY
RADIUS = 5_000


def main(path):
    header = bytearray(227)
    header[:4] = b"LASF"
    header[24:26] = bytes([1, 2])
    header[26:32] = b"GeoCPU"
    header[58:64] = b"GeoCPU"
    struct.pack_into("<HIIBHII", header, 94, 227, 227, 0, 0, 20, COUNT, COUNT)
    struct.pack_into("<3d", header, 131, 0.001, 0.001, 0.001)
    struct.pack_into("<6d", header, 179, 4.999, -5.0, 4.99, -5.0, 0.0, 0.0)
    # First and only return, classification 6. The cloud is a synthetic plane.
    record = struct.Struct("<iiiHBBbBH")
    matches = 0
    with path.open("xb") as file:
        file.write(header)
        for y in range(-5000, 5000, 10):
            # Independent count of lattice points inside the closed circle.
            x_max = isqrt(RADIUS * RADIUS - y * y)
            matches += x_max + min(x_max, 4999) + 1
            file.write(b"".join(record.pack(x, y, 0, 0, 9, 6, 0, 0, 0)
                                for x in range(-5000, 5000)))
    print(f"rows={COUNT} processed={COUNT}\nmatches={matches}")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
