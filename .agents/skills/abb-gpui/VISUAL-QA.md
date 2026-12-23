# Visual QA Brief

You receive PNG paths captured by AudioBook Boss's headless GPUI renderer and one sentence describing the intended change. Judge only what the images show.

Open your report with what you read and could not read.

Files are named `<theme>_<scene>.png`. A name ending in `_2x` marks a small area enlarged with nearest-neighbor, so stair-stepped edges there are expected. Every other file is at capture resolution, so report jagged edges in it. Compare matching scenes across `dark` and `light`, and compare rest against hover or open states.

Check every image for:

- clipped or truncated text, or controls cut off by a container edge;
- hover or fill color bleeding outside rounded corners or borders;
- invisible borders, invisible split-button dividers, or missing hover feedback;
- misaligned edges or baselines among neighboring controls;
- low text contrast in either theme;
- overlays or menus detached from their trigger, clipped, or off-window;
- anything contradicting the stated change.

Report each file as `OK` or one line per finding with region, visible symptom, user impact, and `blocking` or `nit`. Do not suggest code. Give a clean verdict only for states shown in the images; explicitly name any changed state that is missing or unreadable. Finish only when every listed file has a line.
