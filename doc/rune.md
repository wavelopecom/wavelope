# Rune, after building the iPhone proof of concept

What building `ios/` in [Rune](https://github.com/anomalyco/rune) (pinned at `efabe33`, its `dev` branch) showed, in one session: from `references/ios-poc.html` to the app on an iPhone 16e. An impression from use, not a review. The message editor and the animations have since been built in Rune on the Mac too, and compared with gpui: [rune-vs-gpui.md](rune-vs-gpui.md).

## What worked well

- **The mockup's CSS carried over almost line for line:** flexbox, stacked shadows, gradients, clipping, transitions and oklch colors are built in.
- **Motion and touch are first-class:** springs, enter and exit transitions, drag phases, haptics, the safe area and Reduce Motion. A row that swipes sideways in a list that scrolls took one call, `claims_drag_axis(true)`, and the swipe back from the screen's edge is `on_edge_drag`.
- **The testing tools are the best part.** Debug builds take `--snap` (a headless screenshot), `--scene` (a starting state), `--script` (timed taps and drags) and `--tree` (the element tree as JSON). The test `Runtime` takes real touch events, so the swipes were checked in `cargo test` before the app was on a phone. `docs/api-index.md` in Rune's repository has one line per function.
- **It ran on iOS the first time.** Frames took well under a millisecond headless on the Mac.

## Where it pushed back

- **It's young and changes fast.** There's no release to depend on, and much of the API is `#[doc(hidden)]`.
- **Some behavior surprised.**
  - What changes in `poll` lands at once unless it calls `tx.animated()`.
  - Everything mounted after the first frame fades in unless it opts out with `Transition::none()`.
  - The `delay` of the `Anim` given to `animated_height` was ignored, so the rows closing behind a filed thread start from the clock (`ios/src/list.rs`).
  - Reduce Motion can only be read in the view, not from a handler or `poll` (`motion_preference` in `ios/src/lib.rs` works around it).
  - Scripts silently ignore an `"at": [x, y]` position (they want `"x"` and `"y"`) and can't send touches.
- **Custom animations are coarse.** The envelope's arc and the countdown to read are drawn from the clock, the whole view built again each frame. It wouldn't scale to heavier screens.
- **Packaging is up to you:** the Xcode project, the Info.plist and the step that builds the crate (`ios/script/xcode-rust`) were written by hand.
- **The release binary is about 46 MB.**

## Not tried

- Writing mail: the iOS keyboard, autocorrect, dictation and selection. If it feels right, keep going with Rune.
- VoiceOver. The screens set roles and labels, unchecked.
- Performance on the phone while a message counts down and an envelope flies.
- Background sync and notifications, which likely need native code.
- The shared core ([`core/`](development.md#code)). The proof of concept is from before it, with a small store of its own.
