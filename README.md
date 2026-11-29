# Structure of Knowledge (SoK)

**Understand how a field holds together—and turn that understanding into a useful,
traceable research artifact.**

SoK combines a model-independent research skill in the [Agent Skills format](https://agentskills.io/specification)
with a local Rust CLI. The skill guides an
agent through source review, identification of a field's central ideas and their
surrounding context, and the design of a report for a particular reader. The CLI
organizes the resulting records, checks their consistency, and produces reusable
JSON, HTML reports, and optional graph snapshots.

Its starting point comes from Jerome Bruner's structure-of-knowledge curriculum
tradition: understanding a field involves its organizing ideas, their relationships,
and the ways the field establishes and revises knowledge. SoK applies that approach
to research, explanation, learning, and downstream reuse.

## Cognitive Layers

SoK was designed with cognitive layers so that flexible, higher-level work stays
grounded in a shared understanding of the field. The scaffold serves as the
foundational source of truth: it records scope, reviewed evidence, core ideas,
relationships, and the standards used to judge claims. Keeping this foundation
explicit throughout the workflow helps the agent preserve evidence, assumptions,
and uncertainty as it moves from research to interpretation and explanation.

The higher layers let the agent reuse that understanding for flexible tasks shaped
by the user's requirements and prompts, such as answering a question, comparing
approaches, writing a report, or designing a curriculum. This separation supports
different goals and formats while keeping the results traceable to their research
foundation. New evidence or gaps revealed by a task can send the agent back to
revise the scaffold and reconsider the work built on it.

```mermaid
flowchart LR
    L1["Layer 1: Scaffold<br/>(evidence and field structure)"] --> L2["Layer 2: Synthesis<br/>(interpretation and explanation)"] --> L3["Layer 3: Adaptations<br/>(flexible tasks guided by user prompts)"]
```

See the [research workflow](structure-of-knowledge/SKILL.md#workflow) for details.

## What You Can Do with SoK

| Goal | What SoK helps produce |
|---|---|
| Enter an unfamiliar field | A map of its core questions, ideas, methods, evidence standards, and important surrounding context. |
| Investigate a research question | A source-grounded report whose argument and section order follow the findings. |
| Evaluate a supplied corpus or case | Analysis that distinguishes the material being examined from the scholarship or standards used to evaluate it. |
| Choose what to read or learn | A purpose-based literature ladder, or a curriculum with prerequisites, practice, and progress criteria when requested. |
| Continue work across agents or sessions | Research notes, handoff briefs, and optional structured work exchanges that preserve scope, evidence gaps, and decisions. |
| Reuse findings in other tools | Validated report JSON, typed knowledge/evidence/pedagogy packages, and graph snapshots connecting explicitly reviewed report identities. |

The same findings can support a briefing, field map, textbook plan, or corpus plan.
The output depends on the task: a curriculum, frontier survey, or visualization is
included when it helps the reader.

## The Research Logic

**Let the field determine the report.** A field name supplies initial search hints.
Source review reveals the actual knowledge-bearing elements: concepts, cases,
objects, methods, representations, practices, instruments, institutions, datasets,
or disputes. The agent identifies the central ideas and the surrounding elements
needed to understand them, compares organizing forms, and then chooses the thesis
and narrative sequence. New findings can send it back to revise that choice.

**Examine both knowledge and its justification.** SoK distinguishes what a field
knows from how it warrants, disputes, and revises its claims. In an empirical field,
that may involve measurement and uncertainty; in a formal field, proof and
counterexample; in an interpretive field, sources, competing readings, and methods.
The documents being analyzed and the sources justifying an analytical framework
may play different roles.

**Preserve distinctions when simplifying presentation.** A concise report should
retain the assumptions, boundary conditions, technical distinctions, and competing
interpretations that affect its conclusions. Research depth and presentation
length are separate choices.

**Make evidence traceable.** Cataloging a source records that it exists. Reviewed
support connects a claim to a source passage or support note and a review date.
Supporting, qualifying, and contradicting evidence have different meanings;
conflict reviews explain how opposing evidence affects a claim while keeping
uncertainty and disagreement visible.

**Maintain continuity during long research.** The skill guides the agent to keep a
compact research-state record and revisit relevant evidence, assumptions, decisions,
and unresolved disputes before synthesis or resumption. For delegated work, bounded
work orders define a task and its allowed changes; workers return proposals that
are validated before acceptance. See the
[collaboration guide](structure-of-knowledge/references/agent-collaboration.md)
for handoffs and work exchanges.

See the [research protocol](structure-of-knowledge/references/research-protocol.md)
for the detailed approach.

## How the Work Flows

```mermaid
flowchart TD
    subgraph Research["Agent-led research and judgment"]
        Goal["Define the question, reader, and scope"]
        Review["Review foundations, methods, and competing evidence"]
        Map["Identify core ideas, surrounding elements, and relations"]
        Shape["Compare organizing forms and choose the report architecture"]
        Write["Compose the report and its evidence records"]
        Check["Review the argument, counterexamples, and limits"]
        State["Research-state notes: assumptions, decisions, and open gaps"]
        Goal --> Review --> Map --> Shape --> Write --> Check
        Shape -->|Missing evidence| Review
        Check -->|Revise the interpretation| Map
        Map -. Record .-> State
        State -. Reload when resuming .-> Review
    end
    subgraph Artifacts["Local CLI: artifact checks and outputs"]
        Lint["Lint Markdown, sources, and evidence"]
        JSON["Export structured report JSON"]
        Validate["Strictly validate the report"]
        HTML["Render a self-contained HTML report"]
        Graph["Optionally export a graph snapshot"]
        Lint --> JSON --> Validate
        Validate --> HTML
        Validate --> Graph
    end
    Check --> Lint
    Validate -->|Repair reported issues| Write
```

The agent performs the research and chooses the architecture. The CLI checks
structured records, references, evidence metadata, and other artifact contracts.

## Install or Update

The installer downloads a complete release containing the skill and its matching
Rust CLI. Prebuilt bundles support Apple Silicon and Intel Macs (macOS 13 or newer)
and x86-64 Linux (Ubuntu 22.04 or newer). You need `curl` and `tar`; Rust is only
needed for source builds. Automated Windows installation is not yet supported.

```bash
curl -fsSL https://raw.githubusercontent.com/perhyper/SoK/main/install.sh | sh
```

The skill and executable are installed together under
`${CODEX_HOME:-$HOME/.codex}/skills/structure-of-knowledge`. Verify the installation,
check for a newer release, or apply an update:

```bash
SOK_CLI="${CODEX_HOME:-$HOME/.codex}/skills/structure-of-knowledge/bin/sok"
"$SOK_CLI" --version
"$SOK_CLI" update --check
"$SOK_CLI" update
```

Checks compare the installed version, commit, and file hashes with the latest
stable release. Updates replace the skill and CLI together and keep the previous
installation as a backup. Local edits require `--force` before replacement.
Checks are explicit: research commands do not contact the update service, and no
background updater is installed.

To pin a release, add `--release vX.Y.Z` to the installer or `sok update`. Pinned
and source installations change releases only when you explicitly select one.
Rerun the default installer to return to the latest stable channel. For an older
installation without an update receipt, back up any edits and rerun the installer
with `sh -s -- --force` instead of `sh`.

To build a branch, tag, or commit, use a stable Rust toolchain with Cargo:

```bash
curl -fsSL https://raw.githubusercontent.com/perhyper/SoK/main/install.sh | sh -s -- --source --ref main
```

From a local checkout, `make install` builds and installs that checkout as a source
installation. Use `make install INSTALL_FLAGS=--force` to replace locally edited
installed files. The portable skill-only release archive contains no CLI; choose
a platform bundle for a complete installation. See the
[distribution contract](specs/distribution.md) for receipts, recovery, and publishing.

## Start a Research Task

Once your agent has loaded the skill, give it a question, audience, and intended outcome.

```text
Use the structure-of-knowledge skill to investigate computational neuroscience for a
technical reader entering the field. Explain its core ideas and how experimental
methods, models, and evidence fit around them. Review competing perspectives
before choosing the report structure, and give me a focused reading path.
```

For an analysis of supplied documents, specify whether external scholarship is
wanted or the work must remain within the supplied corpus. For a curriculum,
include the learner's starting point and available time.

You can also generate a working scaffold directly from the repository:

```bash
make build
SOK_CLI="$PWD/cli/target/release/sok"
"$SOK_CLI" scaffold --field "computational neuroscience" \
  --learner "technical reader new to the field" \
  --goal "understand the core ideas and their evidence" \
  --output /tmp/sok-scaffold.md
```

The scaffold is a research canvas. Generating it does not perform source review
or determine the final report's table of contents. `handoff-report` prepares
that working material for another agent to continue.

## From Findings to a Report

Reports can follow a causal system, debate, chronology, case comparison, or another
structure suited to the field. Their field elements, architecture decisions, and
narrative order are preserved in JSON and HTML.

After research and composition, use the resolved `$SOK_CLI` from either setup above:

```bash
"$SOK_CLI" lint --stage final --report report.md \
  --sources sources.csv --evidence reviewed-evidence.jsonl --strict
"$SOK_CLI" export-json --stage final --report report.md \
  --sources sources.csv --evidence reviewed-evidence.jsonl --output sok-report.json
"$SOK_CLI" validate-report --input sok-report.json --strict
"$SOK_CLI" render-html --input sok-report.json --output report.html
```

| Artifact | Purpose |
|---|---|
| Working notes and scaffold | Research planning, decisions, gaps, and continuity. |
| `report.md` | Authored narrative and structured input surfaces. |
| `sources.csv` | Bibliographic, access, and source-role metadata. |
| `reviewed-evidence.jsonl` | Reviewed evidence records used to link sources and claims. |
| `sok-report.json` | Structured source of truth for validation and downstream tools. |
| `report.html` | Self-contained reader-facing view of a human report. |
| Optional core, run, and work files | Typed inputs, reproducibility records, and bounded work exchanges. |

Public headings can follow the report's argument. Markers or typed
inputs identify structured surfaces without imposing a universal table of contents.
Private planning context and run/work metadata remain outside the public report.

See the [output contract](structure-of-knowledge/references/output-contract.md)
for authoring formats, the
[machine contract](structure-of-knowledge/references/machine-contract.md) for
optional typed inputs and compatibility, and the
[CLI workflow](structure-of-knowledge/references/cli-workflow.md) for command details.

## Connect Findings Across Reports

Graph snapshots connect findings across reports while preserving their sources
and the meaning of each relationship. They are rebuildable views of validated
reports, with distinct assertions kept separate.

Create a collection manifest alongside your reports:

```json
{
  "schema_version": "sok-graph-input/v1",
  "reports": [
    {"report_id": "quantum-sensing", "path": "sensing/sok-report.json"},
    {"report_id": "quantum-information", "path": "information/sok-report.json"}
  ]
}
```

```bash
"$SOK_CLI" export-graph --input collection.json --output graph.json
```

Input reports must pass strict validation. Each entity is scoped to its report
and exact revision; equal names or local IDs do not imply equivalence. Explicitly
reviewed links can record equivalence, relatedness, or difference across reports.

See the [graph contract](specs/graph-interchange.md) for snapshot semantics and
limits, and the [graph input schema](specs/sok-graph-input.schema.json) for the
manifest and identity-link format.

## Other Tools

Run `"$SOK_CLI" <command> --help` for options.

| Task | Commands |
|---|---|
| Set up and scope work | `init`, `brief`, `scaffold`, `specificity` |
| Prepare a handoff | `handoff-report`, `work` |
| Manage sources | `source-template`, `audit-sources`, `download-sources`, `ingest last` |
| Check and publish local artifacts | `lint`, `export-json`, `validate-report`, `render-html` |
| Reuse and maintain structured data | `export-graph`, `migrate-ids` |
| Check saved contract fixtures | `eval conformance` |

Source downloads follow declared access permissions; paid or restricted sources
normally remain metadata-only. `ingest last` produces cataloged candidates and
**overwrites its output**, so keep reviewed evidence in a separate file.

## Development

The portable skill lives in `structure-of-knowledge/`; the Rust crate lives in
`cli/`. Installed skills contain the compiled `bin/sok` executable, without Rust
sources or build artifacts. Contracts live in [specs/](specs/).

```bash
make test
make vet
make test-install
make build
```

The [blueprint](https://github.com/perhyper/SoK/blob/main/BLUEPRINT.md) describes the project's educational aims and the scholarship behind them.

## License

[MIT](LICENSE).
