# Contributing to Frameworks

Frameworks is maintained by a single maintainer. Contributions are welcome when they serve the product's established direction and meet its engineering requirements. The maintainer retains final authority over scope, architecture, priorities, review, and acceptance.

## Scope and authority

Read [the technical canon](docs/Frameworks_Canon.md) before proposing changes. It is the normative engineering authority; this policy does not replace it or grant exceptions.

Frameworks is a Rust-first visual programming and gameplay platform for Godot, including native Rust AOT compilation and GAS_Core. The game adapts to Frameworks, never the reverse. Game-specific logic belongs in consumer projects. Requests for a second compiler backend, a runtime VM, unauthorized upstream code reuse, or speculative infrastructure contrary to the canon are outside scope.

## Reporting defects

Use the bug report form. Provide an exact version or commit, environment, minimal reproduction, expected and actual behavior, and relevant diagnostics. Attach a minimal .fwdoc in a ZIP when applicable; explain its absence otherwise. Never publish credentials or private data. Reports lacking actionable evidence may be closed and reconsidered when evidence becomes available.

## Proposing features

Use the feature request form. Explain the problem, general-purpose benefit, alternatives, acceptance criteria, and maintenance impact. Obtain maintainer approval before substantial implementation. An open issue is not an accepted roadmap item.

## Pull requests

Discuss substantial changes before writing code. Submit cohesive changes against the current supported branch, with evidence and the required checklist. Do not combine unrelated cleanup with a functional change.

Production contributions must comply with every engineering policy in the canon, including hexagonal architecture, unidirectional data flow, strong typing, immutability, explicit ownership, the 450-line production file limit, no dependency cycles, no unsafe or panic in core, no engine dependencies in domain code, no runtime VM, no silent failure, no regressions, and premium UI requirements. Do not introduce unwrap or expect shortcuts; use explicit error handling. Respect hot-path restrictions and the canon's test-specific rules. Do not evade limits through meaningless wrappers or compressed code.

Run the applicable canonical local verification commands and provide actual results. Disclose skipped checks and limitations. Passing tests alone do not establish architectural compliance. Do not weaken tests, invent evidence, or claim unsupported parity. Follow the repository's existing licenses and provenance rules; third-party reference code must not be copied without authorization.

## Maintenance expectations

There is no guaranteed response time, review deadline, feature delivery date, or individual support commitment. The maintainer may decline, close, defer, or request changes to issues and pull requests based on scope, evidence, complexity, compatibility, available time, and long-term maintenance cost. A working implementation does not guarantee acceptance. Repeated requests do not change priorities.

Keep discussions technical, respectful, and focused on reproducible facts. Do not pressure the maintainer for status updates or exceptions. Sustainable maintenance and product quality take precedence over the number of accepted contributions.

Contributions remain subject to the repository's applicable licensing terms. This policy creates no additional license grant or support obligation.
