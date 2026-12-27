# Font attribution

`NotoSansKR-Subset.ttf` is a subset of Noto Sans CJK KR Regular (Version
2.004). Its source is `Sans/Variable/TTF/Subset/NotoSansKR-VF.ttf` in
[`notofonts/noto-cjk`](https://github.com/notofonts/noto-cjk), revision
`f8d157532fbfaeda587e826d4cd5b21a49186f7c`. The variable font was instantiated
at weight 400 and subsetted to the Hangul Jamo and Hangul syllable Unicode
ranges so all 11,172 modern Hangul syllables are available offline.

The font is distributed under the SIL Open Font License 1.1; the complete
license is included as `OFL-Noto-Sans-CJK.txt`. The source copyright notice
and font name metadata are retained in the subset.

## Where each font's license is

| Font files | License | Text |
| --- | --- | --- |
| Commit Mono, Fira Code, Go Noto Current, JetBrains Mono, Monoisome, Noto Color Emoji, Recursive, iA Writer Mono S | SIL OFL 1.1 | `LICENSE_OFL.txt` |
| DaddyTimeMono | SIL OFL 1.1 | `LICENSE.md` |
| Noto Sans KR | SIL OFL 1.1 | `OFL-Noto-Sans-CJK.txt` |
| Roboto | Apache 2.0 | `LICENSE-APACHE` in the repository root |
| Symbols Nerd Font Mono | MIT (Powerline Extra part) | `LICENSE_POWERLINE_EXTRA.txt` |
| monofur (`monof55.ttf`, `monof56.ttf`) | Freeware, must travel with its text file | `monof_tt.txt` |
| saxMono | Freeware, unchanged copies only | `s.a.x. Software License.txt` |

These files must ship with every package that contains the app.

## Removed fonts

Two fonts were removed in December 2026. `fonts::current_family_name` maps
their names to a bundled font, so old themes and settings still load.

- **Code New Roman** (`cnr.otf`): the license text inside the font says "You
  can not redistribute and/or modify it" and, in the next line, that it is
  under the OFL. Those contradict each other, so it is not safe to ship.
- **Serious Shanns** (`SeriousShanns-Light.otf`): removed by choice.
