import re, sys
def main(path):
    jmp = 0; jcc = 0; execd = 0; ir = None
    for line in open(path):
        if line.startswith("jump="):
            jmp += int(line[5:].split()[0])
        elif line.startswith("jcnd="):
            a, b = line[5:].split()[0].split("/")
            jcc += int(a); execd += int(b)
        elif line.startswith("summary:"):
            ir = int(line.split()[1])
    print(f"Ir {ir} jmp {jmp} jcc_taken {jcc} jcc_exec {execd} taken_total {jmp+jcc}")
main(sys.argv[1])
