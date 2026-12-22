# The original GAS_Engine at 89d829527a036e6b4610966087f993c6e98172b6, run 2026-12-22

Its own tests, unchanged, on an exported copy outside Frameworks:

```text
godot --headless --path <copy> -s res://addons/gut/gut_cmdln.gd -gtest=res://test/unit/test_effect_index_scaling.gd,res://test/unit/test_semantic_effect_membership.gd,res://test/unit/test_indexed_search_performance_certification.gd -gexit
```

3 scripts, 21 tests, 21 passing, 1580 asserts, exit code 0. The table the last script wrote follows.

# Indexed search performance certification

Written by `test/unit/test_indexed_search_performance_certification.gd` on every
suite run. Microseconds, on the machine named below: a number here is a
fact about that machine and nothing in the suite fails for it. What the
suite does fail for is structural and is in the table after this one.

## The machine and the build

| what | value |
|---|---|
| CPU | Intel(R) Core(TM) i7-14700F |
| cores | 28 |
| RAM (MiB) | 65370 |
| OS | Windows 10.0.26300 |
| Godot | 4.8-stable (steam) |
| build | debug |
| warmup runs | 1 |
| measured runs | 5 |

## What each load cost

| load | scale | runs | p50 us | p95 us | p99 us | objects left | static delta bytes | sampled static peak delta bytes |
|---|---|---|---|---|---|---|---|---|
| apply effects | 100 | 5 | 19418.0 | 19923.0 | 19923.0 | 0 | 152 | 152 |
| apply effects | 1000 | 5 | 189555.0 | 194491.0 | 194491.0 | 0 | 152 | 152 |
| apply effects | 10000 | 5 | 1956964.0 | 1996794.0 | 1996794.0 | 0 | 152 | 152 |
| apply effects across twenty targets | 100 | 5 | 35019.0 | 35129.0 | 35129.0 | 0 | 152 | 152 |
| grant abilities | 10 | 5 | 897.0 | 1128.0 | 1128.0 | 51 | 52016 | 78996 |
| grant abilities | 100 | 5 | 8242.0 | 8609.0 | 8609.0 | 97 | 94792 | 374360 |
| grant abilities | 1000 | 5 | 79879.0 | 81213.0 | 81213.0 | 1 | 5128 | 2816444 |
| tag lookups | 10000 | 5 | 7912.0 | 8110.0 | 8110.0 | 0 | 152 | 152 |
| tag-change reevaluations | 1000 | 5 | 91309.0 | 93138.0 | 93138.0 | 0 | 152 | 152 |
| stack candidate searches | 1000 | 5 | 3512.0 | 3740.0 | 3740.0 | 0 | 152 | 152 |

## What the suite actually fails for

The work that used to read every effect, or every set, on a character
does not grow with how many there are. Asserted rather than reported,
because the counts are the same on every machine:

- a stack search compares at most the effects sharing its definition,
  whether a hundred or ten thousand are standing;
- a tag change reevaluates only the effects whose requirements name that
  tag or an ancestor of it;
- a thousand applications and removals leave the index holding nothing;
- effects coming and going never ask a set again which attributes it
  declares, and granting a tag asks only the effects whose requirements
  are about it - those two in `test/unit/test_effect_application_certification.gd`.

`test/unit/test_indexed_search_performance_certification.gd::test_the_stack_search_does_not_grow_with_the_crowd`
