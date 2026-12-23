# GeoCPU examples

[Project](../README.md) · [Assembly reference](../docs/isa.md) · [Input formats](../docs/point-clouds.md) · [License](../LICENSE)

Each link below opens the input or the program. Coordinates are integer millimetres in a common Cartesian frame. The commands in the technical guides document the author's experiments. Building or running the code requires [permission](../LICENSE).

## Start with a roof

[roof.geo](roof.geo) defines a plane through three points. Moving 6 m east lowers the roof by 3 m. Moving north leaves the height unchanged. The slope is arctan(3/6), or **26.565051°**. Downhill is east, or **90°** clockwise from north.

![The three roof samples, the normal, the slope and the downhill direction](../docs/roof.svg)

[fit.geo](fit.geo) stores six samples on another plane with the same slope. `GFIT` estimates the normal and the root mean square (RMS) perpendicular distance. `GPLANAR` tests that distance against 50 mm before the program reads the slope and aspect.

## Read a program by its last result

| Source | Question | Expected result |
| --- | --- | --- |
| [walk.geo](walk.geo) | When do 2 m steps leave a closed 5 m sphere? | On the third step, `F0` clears and `D0` becomes 6 m. |
| [stations.geo](stations.geo) | Which station is closest to 240.5 m? | The 240 m key wins the tie. Its stored value points to the 239 m station. |
| [knn.geo](knn.geo) | Which three keys are nearest the origin? | 2 m, 3 m and 3 m. The −3 m X coordinate wins the tie with +3 m. |
| [radius.geo](radius.geo) with [points.csv](points.csv) | Is the boundary included? | The mask is `1, 1, 0, 0, 0, 1` in source order. |

`GNEAR` and `GKNN` return addresses. Use `LOAD` to retrieve a value. The [station program](stations.geo) deliberately stores different keys and values.

## Why the ridge is rough

The [cloud](surface/cloud.csv), [queries](surface/queries.csv) and [ground controls](surface/ground.csv) describe a synthetic gable and a patch of level ground. The [surface example](../docs/point-clouds.md#local-surface-analysis) uses the six nearest distinct keys, ordinary least squares and a 100 mm tolerance.

| Query | Downhill | Label |
| --- | --- | --- |
| West roof face | 270° | `roof_candidate` |
| East roof face | 90° | `roof_candidate` |
| Ridge | Undefined | `rough` |
| Ground | Undefined | `terrain_candidate` |

The ridge query sees samples at 9, 10 and 9 m on both rows. Their mean height is 9⅓ m. The best single plane is horizontal, with an RMS residual of about **471 mm**. The two faces are individually planar. Their combined neighbourhood exceeds the tolerance.

See the [2.3 technical guide](../docs/guide-2.3.md) for trace playback, the [Illinois experiment](../docs/benchmark.md#surface-analysis-on-illinois-lidar) for measured data and the [3.0 reconstruction](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/guide-3.0.md) for the separate building model.
