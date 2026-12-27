# Faulty programs

Each folder holds one defect, written without `unsafe` where the language allows it (the dangling
pointer and element reference cases need one `unsafe` read in Firn). A program that carries on
prints `survived`. Verdicts come from `harness/safety.py`. A missing source file means the
language cannot express the case.
