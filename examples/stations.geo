# Record one station per metre. Each address stores its predecessor.
POINT  P0 1 0 0 0
POINT  P1 1 1000 0 0
POINT  P2 1 240500 0 0
VECTOR V0 1 1000 0 0
VECTOR V1 1 -1000 0 0
RADIUS R0 320000

next:
MOVE    P3 P1 V1
STORE   P1 P3
GNEAR   P4 P2
LOAD    P5 P4
MOVE    P1 P1 V0
GWITHIN F0 P1 P0 R0
JTRUE   F0 next

# The 240 m and 241 m stations tie. Lower X wins.
GDIST D0 P2 P4
HALT
