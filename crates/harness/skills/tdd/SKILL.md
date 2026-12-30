---
title: TDD — RED, GREEN, REFACTOR
when: Use when implementing any behaviour with testable logic. Write the failing test first, watch it fail, then minimal code to pass.
tags: tests, tdd, red-green, implementation
version: 1
uses: 0
---

<!-- Condense of the test-driven-development discipline (obra/superpowers, MIT). -->

RED — write one failing test naming the behaviour. Run it: it must fail for
the right reason (missing behaviour), not a typo. If it passes already, you
are not testing new behaviour.

GREEN — write the minimum code to pass. No features the test did not ask
for (combine with ponytail: rung 1).

REFACTOR — with tests green, remove duplication and clarify names. Tests
stay green at every step; if a refactor needs a test change, stop and think.

Done means: the test failed first (seen), passes now (seen), and the whole
suite still passes. "Should work" is not a state. Deleting code written
before its test is not waste, it is the method.
