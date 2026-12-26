# Inline assembler of the OrientOS kernel and lib/, compared with GNU `as`
# by compiler/src/asm_x86/system.rs.
out dx, al
in al, dx
cli
hlt
pushfq
sti
rdtsc
nop
pause
cpuid
xgetbv
syscall
ud2
div rcx
in eax, dx
out dx, eax
out dx, ax
in ax, dx
mfence
lfence
sfence
wbinvd
clflush [rax]
clflushopt [rax]
cld
rep stosq
repe scasq
setne al
rep movsq
rep movsb
invlpg [rdi]
lidt [rax]
ltr ax
lgdt [rax]
lldt ax
sldt ax
wrmsr
rdmsr
xsetbv
clts
fxsave64 [rdi]
fxrstor64 [rdi]
xsave64 [rdi]
xsaveopt64 [rdi]
xrstor64 [rdi]
stac
clac
ldmxcsr [rdi]
rep stosb
rep stosd
rep insw
rep outsw
rdrand rax
setc dl
rdseed rax
lock cmpxchg byte ptr [r11], dl
btr rax, 1
bts rax, 54
btr rax, 54
monitor
mwait
popfq
bsr rcx,rcx
div rsi
mul rcx
cmovs rsi,rax
cmova rsi,rax
cmovs rdi,rax
cmova rdi,rax
cmovs rcx,rax
cmova rcx,rax
int3
mov rax, cr3
mov cr3, rax
mov cr3, rdi
mov rax, cr2
mov rax, cr0
mov cr0, rax
mov rax, cr4
mov cr4, rax
movzx eax, al
paddq xmm0,xmm1
paddq xmm1,xmm2
paddq xmm2,xmm3
paddq xmm3,xmm4
paddq xmm4,xmm5
paddq xmm5,xmm6
paddq xmm6,xmm7
paddq xmm7,xmm8
paddq xmm8,xmm9
paddq xmm9,xmm10
paddq xmm10,xmm11
paddq xmm11,xmm12
paddq xmm12,xmm13
paddq xmm13,xmm14
paddq xmm14,xmm15
movzx eax, ax
pxor xmm3,xmm3
punpcklbw xmm4,xmm3
punpckhbw xmm8,xmm3
pmullw xmm4,xmm5
pmullw xmm8,xmm5
punpcklbw xmm0,xmm3
punpckhbw xmm1,xmm3
pmullw xmm0,xmm6
pmullw xmm1,xmm6
paddw xmm0,xmm4
paddw xmm1,xmm8
paddw xmm0,xmm7
paddw xmm1,xmm7
psrlw xmm2,8
paddw xmm0,xmm2
psrlw xmm0,8
paddw xmm1,xmm2
psrlw xmm1,8
packuswb xmm0,xmm1
movzx eax, byte ptr [r11]
pxor xmm15,xmm15
pshuflw xmm10,xmm10,0
pshufd xmm10,xmm10,0
pcmpeqd xmm11,xmm11
psrld xmm11,8
pxor xmm0,xmm0
pxor xmm1,xmm1
punpckldq xmm6,xmm4
punpckldq xmm7,xmm4
punpcklbw xmm6,xmm15
punpcklbw xmm7,xmm15
paddw xmm0,xmm6
movzx edi,ax
pshuflw xmm8,xmm8,0
pshufd xmm8,xmm8,0
pshuflw xmm9,xmm9,0
pshufd xmm9,xmm9,0
pmulhuw xmm2,xmm8
pmullw xmm4,xmm9
paddw xmm2,xmm4
paddw xmm2,xmm10
psrlw xmm2,3
pmulhuw xmm3,xmm8
pmullw xmm5,xmm9
paddw xmm3,xmm5
paddw xmm3,xmm10
psrlw xmm3,3
packuswb xmm2,xmm3
pand xmm2,xmm11
psrldq xmm2,4
psubw xmm0,xmm6
psubw xmm1,xmm7
movzx eax,ax
movzx r11d,r11w
punpcklbw xmm4,xmm15
punpckhbw xmm5,xmm15
paddw xmm6,xmm4
paddw xmm7,xmm5
movzx ecx,ax
paddw xmm1,xmm5
psubw xmm0,xmm4
psubw xmm1,xmm5
pshuflw xmm1,xmm1,0
pshufd xmm1,xmm1,0
punpcklqdq xmm2,xmm2
pshuflw xmm3,xmm3,0
pshufd xmm3,xmm3,0
pcmpeqd xmm4,xmm4
psrld xmm4,8
movzx esi,si
punpcklbw xmm6,xmm0
punpckhbw xmm7,xmm0
pmullw xmm6,xmm1
pmullw xmm7,xmm1
paddw xmm6,xmm2
paddw xmm7,xmm2
pmulhuw xmm6,xmm3
pmulhuw xmm7,xmm3
psrlw xmm6,3
psrlw xmm7,3
paddw xmm6,xmm8
paddw xmm7,xmm9
packuswb xmm6,xmm7
pand xmm6,xmm4
mov cr4, r9
mov r12, cr8
mov cr8, rax
mov rax, dr6
mov dr7, rax
invlpg [r12]
invlpg [r13+rax*8+16]
lgdt [rsp]
lidt [rbp]
ltr r9w
str ax
xsave64 [r12]
xrstor64 [r13]
clflush [r8]
clflushopt [r15+64]
fxsave64 [rdi+8]
ldmxcsr [rsp+4]
stmxcsr [rsp]
rdrand r11
rdseed r12
swapgs
sysretq
rdtscp
mov eax, gs
mov ax, fs
mov ax, es
mov ax, ds
mov rax, fs
mov r9d, ss
mov ax, cs
mov ds, ax
mov es, ax
mov fs, r9w
mov gs, eax
mov ss, ax
mov rax, qword ptr gs:[224]
str r10w
sldt word ptr [rax]
vmovdqu ymm0,[rdi]
vmovdqu ymm9,[rdi+32]
vmovdqu ymm15,[rsi+rcx*8+480]
vmovdqu [rdi],ymm0
vmovdqu [r12+128],ymm8
vmovdqu ymm1,ymm2
vmovdqu ymm3,[r13]
vmovdqu64 zmm0,[rdi]
vmovdqu64 zmm31,[rdi+64]
vmovdqu64 zmm7,[rsp+1984]
vmovdqu64 [rdi+100],zmm17
vmovdqu64 [r8+r9*4+128],zmm1
vmovdqu64 zmm2,zmm30
vpaddq ymm0,ymm1,ymm2
vpaddq ymm8,ymm9,ymm10
vpaddq ymm1,ymm2,ymm11
vpaddq zmm0,zmm1,zmm2
vpaddq zmm31,zmm16,zmm8
vpaddq zmm9,zmm25,zmm24
pushfq; pop rax; cli
cli;hlt # a comment; not a statement
pmaddwd xmm1,xmm2
pmaddwd xmm9, xmmword ptr [rsi]
paddsw xmm0,xmm8
