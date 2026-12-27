# Issues
Format: `### I-NNN · date · open|fixed · title`, then symptom / cause / tried / fix / commit.

### I-001 · 2026-12-27 · fixed · Restored links pointed to the WinPE drive letter
- symptom: symlinks to E:\... became Z:\... after a restore to Z:
- cause: wimlib fixes absolute links (rpfix) by default when a whole volume is captured
- impact: links such as C:\Users\All Users would break in the restored Windows
- tags: wimlib, restore
- fix (2026-12-27): --norpfix on capture, append and apply; e2e compares link targets, VM restore confirmed them
