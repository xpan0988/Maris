# GPT ↔ DeepSeek · 26 December 2026

**Passed on one Mac with live accounts.** [Release GIF](../../../docs/assets/maris-gpt-deepseek.gif) · 34.1 seconds. Selected Maris window frames are cropped, captioned and time-compressed. Private paths and pairing codes are omitted. The run used an isolated local development build and the same [tide-lab](tide-lab) folder across three unpaired Bridge views. No remote Host participated.

| Engine and native session | Observed evidence |
| --- | --- |
| Codex 0.170.0 · GPT-6.1 Terra Medium · `01a2b1b2-f8ea-7f60-a3a1-68af005f2c7a` | Turn 1 left a function stub and a TODO with hours 6 and 18. Turn 2 changed the hours to 7 and 19 only in chat. Both turns used the same ID. |
| DSH 0.3.0-rc.2 · DeepSeek-V4.1-Flash Max · `b3831b7e-caf6-4698-835c-0b4be35af732` | The native route was `deepseek-account/deepseek-flash`. DSH called `mcp__maris__read` for S1 turns 1 and 2 separately, wrote [tide.py](tide-lab/tide.py) and [test_tide.py](tide-lab/test_tide.py), and ran the test. Turn 2 in the same session returned `Tide-742`. Despite the rerun request, there was no second shell call in DSH. |
| Codex 0.170.0 · GPT-6.1 Terra Medium · `01a2b1b5-7921-75b3-9e38-bd226455a113` | Codex requested S1 turn 2, part `reply`, through Maris. The read returned `Tide-742: all 24 hours passed.` Neither the prompt nor the files supplied the code. Codex inspected both files, ran the test and returned the matching code, 7 and 19, and 24 passes. File hashes stayed unchanged. |

Both **Continue with…** operations recorded the preceding native session ID in `source_lineage`. Detaching S1 from the final GPT conversation cleared its source list and retained the lineage. A new read after revocation was tested in the separate offline suite. The live run used a manually unfinished task and did not exhaust a quota.

Recheck all inputs from this directory.

```sh
cd tide-lab
python3 -B test_tide.py
```

## Earlier blocked attempt · separate playground

[Live Maris window capture](Maris-live-handoff.gif) · 16 selected frames, cropped and captioned. Both handoffs used **Attach a session…** on this Mac in the same playground. No remote device or scripted model response was used.

| Native session | Observed result |
| --- | --- |
| GPT-6.1 Terra · Medium · Codex `01a2b1ab-c943-7de3-85af-f50f7a435cfd` | Recorded the prompt and its correction. HTTP 402 `deactivated_workspace` prevented generation. No file was created. |
| DeepSeek-V4.1-Flash · Max · DSH `d6a30f88-0fe4-478a-8a24-f5c00fe25192` | Native route `deepseek-account/deepseek-flash`. Called `mcp__maris__outline` then `mcp__maris__read` for S1 turn 1. Wrote and tested [tide.py](playground/tide.py). The final reply checked hour 7 as HIGH and 18 as LOW. |
| GPT-6.1 Terra · Medium · Codex `01a2b1ae-efc6-7252-b0eb-238f7092d671` | Maris bound the DSH session as S1. The same HTTP 402 prevented model execution. No source read or test file from GPT. |

Independent check from this directory, passed for all 24 inputs.

```sh
cd playground
python3 -B -c 'from tide import tide; assert all(tide(h) == ("HIGH" if h in (7,19) else "LOW") for h in range(24))'
```
