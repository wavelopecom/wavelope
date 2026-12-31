# Rune or gpui for Wavelope

Should all of Wavelope move from gpui to [Rune](https://github.com/anomalyco/rune), with an iPhone app coming? To find out, the message editor and the message animations were built again in Rune: [rune-poc/](../rune-poc/README.md). Compared on 22 December 2026, Rune at `24916ef` and gpui at `9fa23a0`. [rune.md](rune.md) has what the iPhone proof of concept showed before it.

## The answer

**Don't move the Mac app. Share its core instead, and keep Rune for the iPhone app's screens.**

- Rune is good enough: the editor and the motion came out close to the Mac app's, in much less code, and typing is no slower.
- A move buys the Mac app little. Its editor, folds and flights are written, tested and fast enough, and about 56,000 of its 80,000 lines outside the tests' own files are in files that use gpui.
- The iPhone isn't a reason to move it. An iPhone app needs its own screens whichever framework draws them. What it can share is the core, which has been a crate of its own since Phase 8 ([`core/`](development.md#code)).
- gpui has an iOS backend as well, so Rune isn't the only one that does both.
- Rune is two months old, with no release. The two commits this repository pins, three days apart, have 1,009 commits between them.

Look at it again when all of these hold: Rune has releases, two or three updates of the pinned commit have gone by without trouble, an editor on it can hold a real reply's quote, and keeping two sets of screens is a cost that's felt.

## Side by side

| | gpui, as Wavelope has it | Rune, the proof of concept |
|---|---|---|
| Editor, lines without tests | 10,910 | 2,877 |
| of which the text field itself | 5,917 | none: `TextEdit` is Rune's |
| Folds and flights, lines without tests | 1,961 | 489 |
| A key and its frame, 3 lines of text (median) | 0.51 ms | 0.14 ms |
| the same, 100 lines | 1.19 ms | 0.56 ms |
| the same, 300 lines | 1.96 ms | 1.36 ms |
| Release binary, stripped | 29.5 MB, the whole app | 46.6 MB, the editor and a list |
| Crates it depends on | 318, the whole app | 55, most of them Rune's own |

- **Lines.** The Mac editor does more, so the gap would narrow in a full port. Left out of the proof of concept: the keyboard's layout following the language, a pill's × and card, inline pictures, forwards, uploads, file rows by keyboard, the store and the sync.
- **Times.** Release builds on this Mac, 205 keys, spellchecking on, CPU only. gpui drew the whole window and Rune a page alone. A frame at 120 Hz has 8.3 ms: nobody would feel either. Rune's come from `cargo test --release --lib measure -- --ignored --nocapture` in `rune-poc/`.

## Where Rune is better

- **Text editing is built in:** rich text, lists, undo, selection, pills, composed characters and the clipboard with its HTML. In gpui all of it is ours to keep up.
- **State is plain.** The view is a function of one struct, with no entities, subscriptions or focus handles to keep in step.
- **Motion takes less.** A shape's shadow follows its outline. gpui only blurs boxes, so `fold/paper.rs` draws the shadow around a folded corner itself.
- **Tests are quicker to write and run.** The whole app runs in a normal `cargo test`, without a window.
- **Hunspell is included,** and agrees with ours on all 73,532 words compared, English and Slovak.

## Where it falls short

- **Its rich text is flat.** There are no quotes in quotes, no lists in quotes, no tables and no alignment, and mail has all of these. We asked for three parts of it in [#11725](https://github.com/anomalyco/rune/issues/11725). It was closed on 27 December 2026 with a table's cells kept apart as it's read ([#12653](https://github.com/anomalyco/rune/pull/12653)) and the rest out of scope: `TextEdit` is meant to stay flat, and a richer editor belongs in a crate on top of it ([#7435](https://github.com/anomalyco/rune/issues/7435)). So moving means writing our own editor again, and most of what `TextEdit` saves is gone.
- **Spellchecking had to be ours.** Rune's uses macOS's checker and can't be told a field's language.
- **Shortcuts on the number row** go by the character typed, not the key, so `⌘⇧8` on a Slovak layout isn't sure to arrive.
- **It moves fast, and much of it is hidden from its docs** (`#[doc(hidden)]`). Where a range of text is drawn, which the link popup needs, was missing at the pinned commit and has been there since 27 December 2026 (`text_range_rects`, [#12611](https://github.com/anomalyco/rune/pull/12611)). It takes no pull requests, only issues.

## The iPhone

Rune is ahead there: `ios/` has run on a phone, with swipes, haptics and the back gesture. gpui's backend, `gpui_ios`, has touch, UIKit text input, the safe area and a back gesture, and no file pickers yet. Its example ran in the simulator at our revision. How it feels on a phone wasn't tried. Background sync, notifications and signing are native work with either.

Next, write mail on the phone in Rune: put this editor in `ios/` and try the keyboard, autocorrect, dictation, selecting by touch and VoiceOver on a real iPhone. It's the biggest unknown. If it disappoints, try the same screen in `gpui_ios` before choosing.
