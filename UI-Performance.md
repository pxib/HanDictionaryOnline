# Kotoba UI performance

Measured on Windows with a 144 Hz display. The release build retains the hdrshot software rasterizer, direct softbuffer presentation and the 500 ms cubic transitions. The display allows 6.94 ms per refresh. A 60 Hz display allows 16.67 ms.

## Frame pacing

These are the medians of three runs per build and scale. The arrows compare the original build with the final build.

| Scale | Activity | FPS before → after | Median interval (ms) | 95th percentile interval (ms) | Median draw (ms) |
| --- | --- | ---: | ---: | ---: | ---: |
| 100% | Home hover | 59.0 → 144.1 | 16.95 → 6.98 | 17.29 → 7.37 | 5.50 → 0.53 |
| 100% | About opening | 59.0 → 141.9 | 16.92 → 6.97 | 17.25 → 7.61 | 8.37 → 4.42 |
| 100% | About closing | 58.8 → 144.0 | 16.93 → 6.96 | 17.30 → 7.33 | 7.24 → 4.08 |
| 100% | Kana opening | 58.9 → 94.2 | 16.98 → 10.50 | 17.28 → 13.46 | 12.21 → 8.98 |
| 100% | Dashboard hover | 58.9 → 144.0 | 16.97 → 6.92 | 17.27 → 7.35 | 2.76 → 0.37 |
| 150% | Home hover | 58.8 → 144.0 | 16.93 → 6.95 | 17.25 → 7.34 | 11.40 → 0.58 |
| 150% | About opening | 55.9 → 106.7 | 17.77 → 9.11 | 19.80 → 12.71 | 15.57 → 7.62 |
| 150% | About closing | 58.5 → 115.6 | 17.04 → 8.50 | 17.67 → 10.01 | 14.89 → 7.14 |
| 150% | Kana opening | 42.5 → 56.5 | 23.57 → 17.80 | 26.92 → 22.77 | 22.47 → 15.72 |
| 150% | Dashboard hover | 58.9 → 143.8 | 16.94 → 6.98 | 17.26 → 7.43 | 4.06 → 0.38 |

The median peak working set changed from 36.8 to 37.6 MiB at 100% and from 51.5 to 51.8 MiB at 150%. The final sample on Dashboard was within 0.2 MiB of the original at both scales.

**Remaining delays.** At 150%, the kana chart averaged 56–63 redraws per second across the three final runs. Its scaling animation still repaints most of the window. First entry to Dashboard also remains expensive. Median first-frame time increased from 22.5 to 23.6 ms at 100% and from 27.4 to 33.4 ms at 150%. This is a single cold frame per run. It builds the exercise pool and loads local examples synchronously. The summary speeds up subsequent redraws.

## Results by change

Each row adds one change to the previous row. These are the first instrumented runs at each scale. Draw time includes input, UI work, tessellation, rasterization and the call to present. Dashboard UI time is the part spent inside egui's UI pass. Times are medians. Peak working set is for the complete process over the sequence.

### 100% scaling

| Cumulative build | Hover ms | About ms | Kana ms | Dashboard UI ms | Dashboard draw ms | Peak working set |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original | 5.43 | 8.51 | 11.95 | 0.28 | 2.33 | 37.3 MiB |
| Refresh-aware pacing | 5.25 | 6.96 | 11.80 | 0.27 | 2.25 | 37.4 MiB |
| Fuji patch | 2.16 | 4.13 | 8.56 | 0.26 | 2.52 | 38.6 MiB |
| Dashboard summary | 2.24 | 4.26 | 8.50 | 0.12 | 2.06 | 38.2 MiB |
| Color-only repaint and final safeguards | 0.59 | 4.17 | 8.77 | 0.14 | 0.38 | 38.3 MiB |

### 150% scaling

| Cumulative build | Hover ms | About ms | Kana ms | Dashboard UI ms | Dashboard draw ms | Peak working set |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original | 10.64 | 14.45 | 19.75 | 0.29 | 3.98 | 51.4 MiB |
| Refresh-aware pacing | 10.37 | 14.13 | 21.44 | 0.28 | 3.93 | 51.5 MiB |
| Fuji patch | 3.58 | 7.29 | 13.21 | 0.28 | 3.53 | 51.4 MiB |
| Dashboard summary | 3.49 | 7.15 | 15.98 | 0.13 | 3.54 | 51.5 MiB |
| Color-only repaint and final safeguards | 0.63 | 8.24 | 15.82 | 0.14 | 0.38 | 51.8 MiB |

The first change primarily affected when a frame could begin. At 100%, the median home hover interval went from 16.80 to 7.00 ms in that pass. The next change reused the rendered Fuji image underneath animated controls. The dashboard change replaced repeated exercise collection and separate scans for each skill with a summary that expires on review changes, saves, navigation, retries or a change of day. The last change restricted painting to affected triangles for color changes, with full redraws for geometry, texture, scale or buffer changes. Repaints overlapping artwork use the full image to preserve the original sampling.

## Measurement method

* Used release builds from the same working tree with a temporary timing harness, the default library and a fixed local featured word. The window ran offscreen with the native Windows event loop. Its logical size was 1180 × 780. The two runs used 1180 × 780 and 1770 × 1170 physical pixels, with the higher scale supplied to egui.
* Each run requested 485 consecutive redraws. The pointer alternated over and away from a header tab every 6 frames. The harness opened About at frame 90, closed it at 170, opened the kana chart at 250, closed it at 330 and switched to Dashboard at 410. It timed home hover on frames 32–89 and dashboard hover on 435–484. For each transition it sampled frame intervals from the opening or closing request through the first 500 ms.
* FPS is the reciprocal of mean time between redraw starts. Lower 95th percentile frame intervals mean fewer long gaps. Results measure application timing. Windows compositing, display scanout, idle power and physical input latency were outside this test. The chart samples are short and more variable than the hover samples.
* Sampled the process peak working set counter every 120 ms. The rasterizer's general layer cache stays off. Only the visible dictionary artwork is cached, at most 1,333 × 445 four-byte pixels (2.26 MiB). The cache is released when the banner leaves the frame. Color-only repaints use the previous softbuffer contents and previous mesh list. Dashboard summaries keep counts and up to three weak-card labels.
* Regression checks include timer drift and late wakeups, stale buffers, clip and geometry changes, exact pixel comparison against full rendering at 100%, 125% and 150%, and dashboard refresh after reviews, retries and day changes.
