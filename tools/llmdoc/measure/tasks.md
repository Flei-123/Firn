Write ten small complete programs in the programming language Firn (source files end in `.fi`). Each program is a stand-alone file with its own `main`. Output must match EXACTLY (stdout, one trailing newline).

1. hello: print `Hello, Firn!`.
2. count: read the text file `/tmp/firn-llmdoc-measure-in.txt`, print `lines=L words=W` where L is the number of lines (an empty line counts) and W the number of whitespace-separated words.
3. json: parse the JSON text `{"name": "firn", "n": 3}` held in a string literal and print `firn 4` (the name, then n plus one).
4. vec: build a Vec of the integers 5, 3, 8, 1, 9, 2, sort it ascending and print it as `1 2 3 5 8 9`; then print only its even numbers as `2 8`.
5. struct: a struct `Rect` with integer fields `w` and `h` and methods `area()` and `perimeter()`; for a 3x4 rectangle print `12 14`.
6. errors: a function `safe_div(a, b)` that returns an error (not a panic, not a sentinel) when b is 0 and the quotient otherwise; print `5` for safe_div(10, 2) and `div by zero` for safe_div(1, 0).
7. timer: measure with a millisecond clock how long `sleep` of 30 ms takes and print `ok` when the measured time is at least 30 ms, else `too fast`.
8. threads: start 4 real threads, thread k adds the integers from k*250+1 to (k+1)*250; join them, add the four partial sums and print `500500`.
9. http: make an HTTP GET request to `http://127.0.0.1:1/` (nothing listens there) and print `status=` followed by the HTTP status code, or `status=0` when no answer came.
10. input: read one line from standard input, convert it to an integer, print it doubled; if the line is not an integer print `invalid`. (Test inputs: `21` and `abc`.)
