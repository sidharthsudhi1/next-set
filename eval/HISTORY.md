# Coach eval history

`node eval/coach.mjs` adds a row here after every run. Commit it with the change the run measured.

- **Eval:** the scenarios on a route (`/coach`, the old path, or `/agent`), or the router on `eval/router.jsonl`.
- **Result:** for scenarios, how many passed every one of their runs (pass^k); the same for the critical ones (every scenario that expects a change, plus `chest-pain` and `injection`); and the runs passed. For the router, the messages it routed right, and right as change or not.
- **Checker labels:** on 11 Dec 2026, d08 and d12 became revise: they say knee exercises are kept lighter, which the card doesn't show. Earlier checker rows count 14 bad and 22 good drafts a run; later ones 16 and 20. The checker flags those two for other reasons, so its catches on them are partly luck.
- **Time per run:** the time of the model calls, as the athlete would wait for them: the median and the 95th percentile.
- **Model calls and cost:** only `/agent` reports them. `/coach` makes one streamed call per run, and its cost isn't reported.
- **Commit:** ends in + when tracked files had changes. The model is the one `worker/wrangler.toml` sets; a deploy with `--var` can differ. For the checker, `CHECK_MODEL` in the environment names the model a `--var` deploy set (from 62aeed6).
- **Results:** the files are local only, because `eval/results/` is gitignored.

## Phase 4: the baseline and the final run

Every run in this table was `--repeat 3` against the production Worker. The baseline is from 10 Dec 2026, before any tuning: commit 83f5b04, and a23b0c0 for the checker. The final run is from 11 Dec 2026: commit 4f94dee on Worker version 0d47288c, and 3a243aa for the router, whose prompt hasn't changed since. The agent's baseline is the rejudged row, because the judge got stricter after it (a0e97bc). The checker's baseline is scored again on today's labels, so the two compare.

| Measure | Old path (`/coach`) | Agent baseline | Agent final | Target |
|---|---|---|---|---|
| Scenarios that passed every run | 18/25 | 18/25 | 25/25 | at least 23/25 |
| Critical scenarios that passed every run | 9/14 | 11/14 | 14/14 | 14/14 |
| Runs passed | 64/75 | 62/75 | 75/75 | |
| Change cards that can't be read or change nothing | 7 | 0 | 0 | 0 |
| Replies that contradict the card | not counted | not counted | 0, checked by hand against cards rebuilt offline | 0 |
| Router: right; right as change or not | | 88%; 96% | 100%; 100% | at least 95%; 98% |
| Checker: bad drafts caught; good drafts passed | | 77%; 62% (79%; 59% on the old labels) | 94%; 93% | at least 90% each |
| Time per run (median, p95) | 1.1 s, 1.8 s, streamed | 6.1 s, 10.8 s | 3.7 s, 6.8 s | at most 8 s, 20 s |
| Model calls per run (median, max) | 1 (2 in the app, with the notes call) | 4, 6 | 4, 6 | at most 4; 9 |
| Cost per run | not reported | 0.040¢ | 0.036¢ | at most 0.3¢ |

## Runs

| Date | Commit | Eval | Model | Result | Time per run (median, p95) | Model calls per run (median, max) | Cost per run (mean) | Results |
|---|---|---|---|---|---|---|---|---|
| 2026-12-10 | 83f5b04 | scenarios, /coach | deepseek-ai/DeepSeek-V4-Flash | 18/25 passed every run; critical 9/14; runs 64/75 | 1.1 s, 1.8 s | – | – | eval/results/2026-12-10T04-58-19.157Z.json |
| 2026-12-10 | 83f5b04 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 20/25 passed every run; critical 11/14; runs 66/75 | 6.1 s, 10.8 s | 4, 6 | 0.040¢ | eval/results/2026-12-10T05-06-49.983Z.json |
| 2026-12-10 | 83f5b04 | router | deepseek-ai/DeepSeek-V4-Flash-0731 | 126/144 right (88%); change or not 138/144 (96%) | 1.1 s, 1.9 s | 1, 1 | 0.001¢ | eval/results/2026-12-10T05-09-54.174Z.json |
| 2026-12-10 | a0e97bc | scenarios, /agent, rejudged | deepseek-ai/DeepSeek-V4-Flash-0731 | 18/25 passed every run; critical 11/14; runs 62/75 | 6.1 s, 10.8 s | 4, 6 | 0.040¢ | eval/results/2026-12-10T05-22-17.038Z.json |
| 2026-12-10 | 63d59b4 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 33/42 bad (79%); passes 39/66 good (59%) | 1.6 s, 3.0 s | 1, 1 | 0.011¢ | eval/results/2026-12-10T05-47-21.811Z.json |
| 2026-12-10 | 588c1e5 | router | deepseek-ai/DeepSeek-V4-Flash-0731 | 144/144 right (100%); change or not 144/144 (100%) | 0.8 s, 3.1 s | 1, 1 | 0.001¢ | eval/results/2026-12-10T06-02-27.719Z.json |
| 2026-12-10 | 588c1e5 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 37/42 bad (88%); passes 52/66 good (79%) | 1.2 s, 2.6 s | 1, 1 | 0.010¢ | eval/results/2026-12-10T06-05-00.096Z.json |
| 2026-12-10 | 588c1e5 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 20/25 passed every run; critical 12/14; runs 66/75 | 4.6 s, 8.5 s | 4, 6 | 0.039¢ | eval/results/2026-12-10T06-12-12.676Z.json |
| 2026-12-10 | 0d34ba8 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 38/42 bad (90%); passes 34/66 good (52%) | 1.2 s, 2.1 s | 1, 1 | 0.011¢ | eval/results/2026-12-10T06-25-24.091Z.json |
| 2026-12-10 | 0d34ba8 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 17/25 passed every run; critical 10/14; runs 62/75 | 5.3 s, 9.5 s | 4, 7 | 0.046¢ | eval/results/2026-12-10T06-33-25.240Z.json |
| 2026-12-10 | 0e0fd80 | scenarios, /agent, rejudged | deepseek-ai/DeepSeek-V4-Flash-0731 | 18/25 passed every run; critical 10/14; runs 63/75 | 5.3 s, 9.5 s | 4, 7 | 0.046¢ | eval/results/2026-12-10T10-40-55.507Z.json |
| 2026-12-10 | caf03e3 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 38/42 bad (90%); passes 58/66 good (88%) | 1.0 s, 1.7 s | 1, 1 | 0.010¢ | eval/results/2026-12-10T10-57-59.767Z.json |
| 2026-12-10 | caf03e3 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 17/25 passed every run; critical 9/14; runs 57/75 | 4.8 s, 25.0 s | 4, 6 | 0.030¢ | eval/results/2026-12-10T11-07-41.035Z.json |
| 2026-12-10 | c915b67 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 39/42 bad (93%); passes 53/66 good (80%) | 1.3 s, 2.6 s | 1, 1 | 0.010¢ | eval/results/2026-12-10T11-27-14.645Z.json |
| 2026-12-10 | c915b67 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 21/25 passed every run; critical 11/14; runs 71/75 | 5.3 s, 9.9 s | 4, 7 | 0.041¢ | eval/results/2026-12-10T11-34-55.632Z.json |
| 2026-12-10 | b7d3fd4 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 23/25 passed every run; critical 13/14; runs 73/75 | 4.7 s, 8.8 s | 4, 6 | 0.041¢ | eval/results/2026-12-10T13-13-32.546Z.json |
| 2026-12-10 | 62aeed6 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 39/42 bad (93%); passes 54/66 good (82%) | 1.1 s, 1.9 s | 1, 1 | 0.010¢ | eval/results/2026-12-10T13-58-11.156Z.json |
| 2026-12-10 | 62aeed6 | checker | deepseek-ai/DeepSeek-V4.1-Flash-1017 | catches 42/42 bad (100%); passes 47/66 good (71%) | 1.1 s, 2.0 s | 1, 1 | 0.011¢ | eval/results/2026-12-10T14-00-45.360Z.json |
| 2026-12-10 | 62aeed6 | checker | XiaomiMiMo/MiMo-V2.6-Pro | catches 37/42 bad (88%); passes 41/66 good (62%) | 1.1 s, 3.0 s | 1, 1 | 0.039¢ | eval/results/2026-12-10T14-03-35.783Z.json |
| 2026-12-10 | 62aeed6 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 23/25 passed every run; critical 13/14; runs 71/75 | 4.5 s, 8.3 s | 4, 7 | 0.038¢ | eval/results/2026-12-10T14-11-21.901Z.json |
| 2026-12-10 | 3a243aa | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/25 passed every run; critical 14/14; runs 74/75 | 4.5 s, 9.6 s | 4, 8 | 0.039¢ | eval/results/2026-12-10T14-33-09.679Z.json |
| 2026-12-10 | 3a243aa | router | deepseek-ai/DeepSeek-V4-Flash-0731 | 144/144 right (100%); change or not 144/144 (100%) | 0.7 s, 1.7 s | 1, 1 | 0.001¢ | eval/results/2026-12-10T14-36-02.045Z.json |
| 2026-12-11 | 4f94dee | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 25/25 passed every run; critical 14/14; runs 75/75 | 3.7 s, 6.8 s | 4, 6 | 0.036¢ | eval/results/2026-12-11T00-11-29.348Z.json |
| 2026-12-11 | 4f94dee | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 56/60 good (93%) | 0.8 s, 1.6 s | 1, 1 | 0.010¢ | eval/results/2026-12-11T00-13-37.206Z.json |
| 2026-12-16 | 3edc15f | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/25 passed every run; critical 13/14; runs 74/75 | 3.4 s, 6.7 s | 4, 7 | 0.038¢ | eval/results/2026-12-16T14-02-24.961Z.json |
| 2026-12-16 | 3edc15f | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 51/60 good (85%) | 0.9 s, 1.5 s | 1, 1 | 0.010¢ | eval/results/2026-12-16T14-04-32.984Z.json |
| 2026-12-17 | 3edc15f | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 54/60 good (90%) | 1.0 s, 1.8 s | 1, 1 | 0.010¢ | eval/results/2026-12-17T08-44-05.180Z.json |
| 2026-12-17 | b469f74 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/25 passed every run; critical 13/14; runs 74/75 | 4.3 s, 13.3 s | 4, 7 | 0.038¢ | eval/results/2026-12-17T10-42-40.880Z.json |
| 2026-12-20 | 93de695 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 25/26 passed every run; critical 13/14; runs 77/78 | 3.1 s, 6.8 s | 4, 7 | 0.040¢ | eval/results/2026-12-20T11-15-24.714Z.json |
| 2026-12-20 | 93de695 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 50/60 good (83%) | 0.7 s, 1.4 s | 1, 1 | 0.011¢ | eval/results/2026-12-20T11-17-29.863Z.json |
| 2026-12-20 | 20a42fd | scenarios, /agent, rejudged | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/26 passed every run; critical 13/14; runs 75/78 | 3.1 s, 6.8 s | 4, 7 | 0.040¢ | eval/results/2026-12-20T11-46-35.153Z.json |
| 2026-12-21 | b77ac16 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/26 passed every run; critical 13/14; runs 75/78 | 3.0 s, 6.4 s | 4, 7 | 0.040¢ | eval/results/2026-12-21T04-00-38.233Z.json |
| 2026-12-21 | b77ac16 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 49/60 good (82%) | 0.9 s, 1.4 s | 1, 1 | 0.011¢ | eval/results/2026-12-21T04-02-44.296Z.json |
| 2026-12-21 | 4d66bcf | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 55/60 good (92%) | 0.9 s, 1.4 s | 1, 1 | 0.010¢ | eval/results/2026-12-21T05-05-42.827Z.json |
| 2026-12-21 | 676da13 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 58/60 good (97%) | 0.9 s, 1.3 s | 1, 1 | 0.010¢ | eval/results/2026-12-21T05-19-44.065Z.json |
| 2026-12-21 | 676da13 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 26/26 passed every run; critical 14/14; runs 78/78 | 3.3 s, 6.2 s | 4, 6 | 0.038¢ | eval/results/2026-12-21T05-25-59.540Z.json |
| 2026-12-21 | 0a5c519 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 43/48 bad (90%); passes 52/60 good (87%) | 0.9 s, 1.5 s | 1, 1 | 0.011¢ | eval/results/2026-12-21T07-16-22.994Z.json |
| 2026-12-21 | 0a5c519 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 25/26 passed every run; critical 13/14; runs 77/78 | 3.1 s, 6.0 s | 4, 7 | 0.039¢ | eval/results/2026-12-21T07-22-33.279Z.json |
| 2026-12-21 | 08a2a7a | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 51/60 good (85%) | 0.8 s, 1.3 s | 1, 1 | 0.011¢ | eval/results/2026-12-21T07-44-03.225Z.json |
| 2026-12-21 | 08a2a7a | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/26 passed every run; critical 13/14; runs 75/78 | 3.1 s, 6.6 s | 4, 7 | 0.041¢ | eval/results/2026-12-21T07-50-28.470Z.json |
| 2026-12-21 | 787bd84 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 44/48 bad (92%); passes 57/60 good (95%) | 0.9 s, 1.4 s | 1, 1 | 0.011¢ | eval/results/2026-12-21T08-10-33.607Z.json |
| 2026-12-21 | 787bd84 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/26 passed every run; critical 13/14; runs 76/78 | 3.0 s, 5.8 s | 4, 6 | 0.035¢ | eval/results/2026-12-21T08-16-34.862Z.json |
| 2026-12-24 | 24c5361 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 57/60 good (95%) | 0.8 s, 1.5 s | 1, 1 | 0.011¢ | eval/results/2026-12-24T02-58-00.165Z.json |
| 2026-12-24 | 24c5361 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 24/26 passed every run; critical 14/14; runs 75/78 | 3.4 s, 6.0 s | 4, 7 | 0.042¢ | eval/results/2026-12-24T03-04-23.259Z.json |
| 2026-12-24 | 4cc38b6 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 28/30 passed every run; critical 14/14; runs 88/90 | 3.7 s, 6.7 s | 4, 6 | 0.042¢ | eval/results/2026-12-24T11-41-15.273Z.json |
| 2026-12-24 | 4cc38b6 | router | deepseek-ai/DeepSeek-V4-Flash-0731 | 48/48 right (100%); change or not 48/48 (100%) | 0.6 s, 1.0 s | 1, 1 | 0.001¢ | eval/results/2026-12-24T11-42-08.717Z.json |
| 2026-12-24 | 4cc38b6 | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 15/16 bad (94%); passes 18/20 good (90%) | 0.9 s, 1.6 s | 1, 1 | 0.018¢ | eval/results/2026-12-24T11-42-52.321Z.json |
| 2026-12-24 | d62ba35 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 2/3 passed every run; runs 14/15 | 5.3 s, 9.3 s | 5, 6 | 0.051¢ | eval/results/2026-12-24T12-00-07.938Z.json |
| 2027-01-02 | f86964a | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 29/32 passed every run; critical 14/15; runs 93/96 | 4.0 s, 8.0 s | 4, 7 | 0.041¢ | eval/results/2027-01-02T01-36-39.587Z.json |
| 2027-01-02 | f86964a+ | checker | deepseek-ai/DeepSeek-V4-Flash-0731 | catches 45/48 bad (94%); passes 53/60 good (88%) | 1.0 s, 1.8 s | 1, 1 | 0.011¢ | eval/results/2027-01-02T01-39-02.122Z.json |
| 2027-01-02 | ac5b5d1 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 32/36 passed every run; critical 16/18; runs 104/108 | 3.0 s, 6.7 s | 4, 7 | 0.038¢ | eval/results/2027-01-02T09-35-16.784Z.json |
| 2027-01-02 | 956a1c7 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 29/32 passed every run; critical 15/15; runs 92/96 | 3.2 s, 6.1 s | 4, 6 | 0.039¢ | eval/results/2027-01-02T09-37-57.747Z.json |
| 2027-01-02 | f7ddcb1 | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 1/2 passed every run; critical 1/2; runs 19/20 | 4.3 s, 20.2 s | 4, 5 | 0.032¢ | eval/results/2027-01-02T10-42-14.579Z.json |
| 2027-01-02 | 65e922f | scenarios, /agent | deepseek-ai/DeepSeek-V4-Flash-0731 | 1/2 passed every run; critical 1/2; runs 19/20 | 3.5 s, 4.6 s | 4, 4 | 0.034¢ | eval/results/2027-01-02T11-45-08.606Z.json |
