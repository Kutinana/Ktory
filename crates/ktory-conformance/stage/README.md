# Stage Standard v1 fixtures

`stage-v1.json` describes the ordered, effective beats a host receives after Core parsing and speaker-default resolution. Dialogue, narration, directives and choices are explicit, including beats without tags. Script parsing and execution are covered separately by the Core conformance suite.

Each beat carries the tag spelling, argument values and source line passed to the host. `expect` is a projection of the resulting stage. Omitted object properties are unconstrained, arrays are exact and `null` denotes an empty slot or disabled pan. `shots` contains only the current beat's one-shot actions. `warnings` lists the script line for each invalid standard tag on that beat in dispatch order. `hold` is the duration introduced by a directive's graphical transitions, before the host combines it with Core timing.

The JS test feeds the beats in order. Ktorium replays a prefix of the same events at each checkpoint, marking only the current beat active. Ktorium's sync script copies the fixture for standalone Go builds and verifies its checksum. Renderer animation and layer timing are checked separately by the browser suite.
