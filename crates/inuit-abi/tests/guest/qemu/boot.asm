bits 32
org 0x100000
; Multiboot address fields: load the entire flat image at 1 MiB.
dd 0x1badb002, 0x10000, -(0x1badb002 + 0x10000)
dd $$, $$, image_end, image_end, start
start:
    cli
    cld
    lgdt [gdtr]
    mov eax, cr4
    or eax, 0x620             ; PAE and SSE for clang's C code
    mov cr4, eax
    mov eax, pml4
    mov cr3, eax
    mov ecx, 0xc0000080
    rdmsr
    or eax, 1 << 8            ; EFER.LME
    wrmsr
    mov eax, cr0
    and eax, ~12
    or eax, 0x80010002
    mov cr0, eax
    jmp 8:long_mode

gdt: dq 0, 0x00af9a000000ffff, 0x00cf92000000ffff
gdtr: dw 23
      dd gdt

bits 64
long_mode:
    mov ax, 16
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov esp, 511 << 20
    mov edi, object
    mov esi, cases
    mov edx, image_end
    mov eax, harness
    call rax
    out 0xf4, eax
    hlt

; Leave the 2 MiB below the render stack at 256 MiB unmapped.
align 4096, db 0
pml4: dq pdpt + 3
align 4096, db 0
pdpt: dq pd + 3
align 4096, db 0
pd:
%assign page 0
%rep 256
%if page = 127
    dq 0
%else
    dq (page << 21) + 0x83
%endif
%assign page page + 1
%endrep

times 0x100000 - ($-$$) db 0
harness: incbin 'harness.bin'
object:  incbin 'guest.a'
cases:   incbin 'cases'
image_end:
