# Authoring pilot

Run `sh comparisons/authoring/run.sh` from a trusted checkout. It uses Cargo, Node 22 (22.12.0 or later in that series), npm, uv and Python. Dependencies are installed in target. Only run reviewed source fixtures. React and QML execute code.

Three equivalent interaction tasks use the same initial data from recipes. Each fixture supplies component code and styling. Canto uses the runtime program, React uses JSX in jsdom, and Qt Quick uses an offscreen QQmlEngine with the Basic style. The task inputs, interaction drivers, application host, build configuration and framework libraries are excluded from source counts.

| Case | Canto | React | Qt Quick |
| --- | ---: | ---: | ---: |
| Set gain to 0.75 and toggle mute twice | 190 | 241 | 239 |
| Open the second entry of the queue | 127 | 122 | 188 |
| Toggle alerts and sync | 210 | 256 | 261 |
| Total | 527 | 619 | 688 |

[Raw counts](cost.csv) use tiktoken 0.12.0 with o200k_base, tokenizing each source file independently. The tests check state and event delivery. React uses DOM events, Qt emits control signals, and Canto routes native logical input at two widths. The drivers do not establish equivalent pixels, accessibility or implementation effort. Themes, formatting and widget defaults affect token count. The queue required fewer tokens in React.

## Independent model evaluation

These fixtures were authored in the same development session, with access to each other's implementations. They measure source length only. They cannot establish which library a model prefers, completion time, first-attempt success, or an overall winner. For independent evaluation, use a fresh context for each task and toolkit, randomize toolkit order, pin the model and tool versions, supply identical task data and an equal reference budget, and record actual input/output tokens and elapsed time from the provider. Retain failures. Report first-attempt and repaired pass rates separately. Review generated code before running it in an isolated environment. No model provider is contacted by this script.

### Offline trial protocol

Use one frozen checkout and an equal reference budget. Generate a seeded block
of nine prompts per round. Give only one prompt to each new session, without
other outputs or the reference fixtures. Collect up to two repairs using only
the previous attempt's harness errors. Review code before running a disposable,
isolated checkout with the matching interaction driver above. Keep the full
driver logs and review rendering separately. Never execute generated code in
a checkout with credentials.

```sh
python3 comparisons/authoring/trials.py --rounds 3 --seed 216 > target/plan.jsonl
python3 comparisons/authoring/trials.py --rounds 3 --seed 216 --records target/records.jsonl
python3 -B comparisons/authoring/test_trials.py
```

Each JSON line in records has the plan `id`, a distinct `session` identifier,
a pinned `model`, an `environment` identifier covering all tool versions and
reference budgets, and an ordered `attempts` array. Each attempt records a
boolean `passed`, an `evidence` log reference, integer `input_tokens`,
`output_tokens`, `elapsed_ms` and `cost_microusd` (millionths of a US dollar).
Use actual provider usage, including failed attempts. The scorer rejects
incomplete plans and mixed model revisions. It does not call a provider,
estimate billing or execute submissions.

The three checked-in React, QML and Canto fixtures were rerun locally after the
dependency update. All interaction checks passed, including both Canto viewport
sizes. The source token counts matched cost.csv. A separate on-device pilot follows.

### On-device first-attempt pilot

On 2026-12-30, Apple M4 Max, macOS 27.2.1 (26B131), Swift 6.4.4, Apple
FoundationModels `SystemLanguageModel.default`. One shuffled round with seed
216 used a fresh session for each request, no tools, examples, network calls
or repairs, greedy sampling and a 768-token response cap. The exact model
asset revision was not recorded. [Trial observations](local.csv) include
response fingerprints and failed structural checks. Raw responses stay in
the local target directory as untrusted text.

| Toolkit | Responses | Prompt tokens | Response tokens | Median response ms | All markers present |
| --- | ---: | ---: | ---: | ---: | ---: |
| Canto | 3 | 301 | 1,158 | 7,591 | 0/3 |
| React | 3 | 283 | 924 | 5,942 | 0/3 |
| Qt Quick | 3 | 292 | 886 | 4,631 | 0/3 |

Token counts use the local tokenizer on prompt and response strings separately.
They exclude system instructions. Timings cover the response call only, totaling
54,859 ms. Compilation, token counting and session setup are excluded.

The static screen checks fenced output, delimiters and selected interface
markers. It parses Canto XML and checks expected props, IDs, event hooks and
a settings breakpoint where applicable. The checks were refined during review,
and all nine existing fixture sources contain the expected markers. Manual
review found HTML or script markup in the Canto answers, missing control
updates and an undeclared module in React, and missing required properties
in QML. **None of the generated submissions was executed.** Interaction pass
rates, visual fidelity, repair costs and relative toolkit quality remain
unknown. Each case has one sample. Prompts include toolkit-specific contracts,
including queue guidance on unrelated cases.

Reproduce on an available on-device model with the macOS SDK and Swift.

```sh
mkdir -p target/authoring
python3 -B comparisons/authoring/trials.py --rounds 1 --seed 216 > target/authoring/216-plan.jsonl
xcrun swift comparisons/authoring/local.swift < target/authoring/216-plan.jsonl > target/authoring/216-raw.jsonl
python3 -B comparisons/authoring/static_review.py < target/authoring/216-raw.jsonl
python3 -B comparisons/authoring/test_static_review.py
```
