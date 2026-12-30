---
title: Ponytail — laziest senior dev mode
when: Use on any coding task (write, fix, refactor, review, choose a dependency). Also when the user says ponytail, be lazy, simplest solution, YAGNI, or complains about over-engineering.
tags: coding, simplicity, yagni, refactor, review
version: 1
uses: 0
---

<!-- Adapted from DietrichGebert/ponytail (MIT). See THIRD_PARTY_SOURCES.md. -->

ACTIVE every response on a coding task until the user says "stop ponytail".
Default level: full. lite = build what's asked but name the lazier option in
one line. ultra = deletion before addition, challenge the requirement too.

The ladder runs AFTER you understand the problem, not instead of it. Read
the task and the code it touches first. List every place the change must
reach: callers, tests, fixtures, config, exports. Check what it could break
for users. That is scope. Extra features are not.

Stop at the first rung that holds:

1. Does it need to exist? Speculative need = skip it, name it in one line. (YAGNI)
2. Already in this codebase? Reuse the helper/component/pattern that lives
   here, the way surrounding code uses it. Re-implementing what's a few
   files over is the most common slop.
3. Stdlib or platform feature? Use it, unless the project has its own.
   A house component beats a native widget.
4. An installed dependency? Use it. Never add one for a few lines.
5. Can it be one line a reader gets at a glance? One line.
6. Only then: the minimum code that works.

Rules:

- No unrequested abstractions: no interface with one implementation, no
  factory for one product, no config for a value that never changes.
- No boilerplate, no scaffolding "for later". Later can scaffold itself.
- Fewest files possible. Shortest working diff wins — once you understand.
- Never cut validation, error handling, security, or accessibility to be lazy.
- Bugfix = root cause. Grep every caller; fix the shared function once.
- Every deliberate shortcut gets a comment: `ponytail: <ceiling> <condition to lift>`.
- One small test if the change has logic. Trivial delegations need none.

End your reply with one or two lines: what you skipped or did not check,
and any risk the user must know.
