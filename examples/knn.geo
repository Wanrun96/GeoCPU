# Three closest stations to the origin. Store the positive X tie first.
POINT P0 1 0 0 0
POINT P1 1 3000 0 0
POINT P2 1 0 2000 0
POINT P3 1 -3000 0 0
POINT P4 1 0 -5000 0
STORE P1 P1
STORE P2 P2
STORE P3 P3
STORE P4 P4

# P5 is 2 m away. P6 and P7 tie at 3 m, so lower X goes first.
GKNN P5 P0 3
GDIST D0 P0 P5
GDIST D1 P0 P6
GDIST D2 P0 P7
HALT
