# Walk east in steps of 2 metres until outside a closed 5 metre sphere.
POINT P0 1 0 0 0
POINT P1 1 0 0 0
VECTOR V0 1 2000 0 0
RADIUS R0 5000
step:
GMOVE P0 P0 V0
GWITHIN F0 P0 P1 R0
JTRUE F0 step
GDIST D0 P0 P1
HALT
