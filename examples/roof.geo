# Synthetic roof in local east, north, up axes (millimetres).
# The east eave is 3 m lower after 6 m of horizontal run.
POINT P0 1 0    0    20000
POINT P1 1 6000 0    17000
POINT P2 1 0    8000 20000

# Direct plane calculation.
GNORMAL N0 P0 P1 P2
GSLOPE A0 N0             # 26.565051 degrees from horizontal
GASPECT A1 N0            # 90 degrees, downhill to the east
GSLOPE A2 P0 P1          # signed descent of -26.565051 degrees

# Equivalent normal via the two edges and their area vector.
DELTA V0 P0 P1
DELTA V1 P0 P2
GCROSS C0 V0 V1
GNORMAL N1 C0
GANGLE A3 V0 V1          # the edges are perpendicular

# Sample a point halfway along the eastern descent.
GMID P3 P0 P1
GBOUND B0 P0 P1
GINSIDE F0 P3 B0
GDIST D0 P0 P3

# Turn the first edge north about the up axis.
VECTOR V2 1 0 0 1
ANGLE A4 90
GROTATE V3 V0 V2 A4
GMOVE P4 P0 V3

# Find the nearest surveyed vertex to the rotated endpoint.
STORE P0 P0
STORE P1 P1
STORE P2 P2
GNEAR P5 P4              # P2
GDIST D1 P4 P5           # sqrt(13) metres
