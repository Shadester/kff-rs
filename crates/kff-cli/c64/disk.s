; The C64 side of `kff serve` with disk images. It catches the KERNAL calls for files of one
; device number, and leaves the work to the computer, which sends pieces of code to run
; here. It uses no memory of the C64, only the RAM of the cartridge at $df00. SYS 57088
; turns it on again after RUN/STOP+RESTORE.
;
; C64 to host: "KF", the number of the call, A, X, Y. For CLOSE, X is the file as well.
; Host to C64: length, code. It runs at `overlay`, with Y the length and X 0, and ends with
; a jump to `more` for the next piece, or RTS to the caller of the KERNAL.
;
; The build for VICE runs from the RAM of a GEORAM, which is at $de00, so the 6551 is at
; $df00 there.
;
;   cl65 -t c64 -C c64-asm.cfg -u __EXEHDR__ disk.s -o disk.prg && rm disk.o
;   cl65 -t c64 -C c64-asm.cfg -u __EXEHDR__ --asm-define ACIA --asm-define ACIA_BASE=0xdf00 disk.s -o disk-vice.prg && rm disk.o

.include "usb.inc"

.ifdef ACIA
RESIDENT = $de00
.else
RESIDENT = $df00
.endif
LDTND   = $98           ; number of open files
DFLTN   = $99           ; device for input
DFLTO   = $9a           ; device for output
DEVICE  = $ba
NDX     = $c6
FAT     = $0263         ; devices of the open files
KEYD    = $0277
CHROUT  = $ffd2
LOOKUP  = $f314         ; X = index of the open file A, and Z set if there is one
NEW     = $a644
READY   = $a474

        ldx #0
copy:   lda image,x
        sta RESIDENT,x
        inx
        bne copy
        usb_init
        jsr RESIDENT
        jsr NEW
        lda autorun
        beq done
        ldx #0                  ; type it, as a person would
:       lda command,x
        beq :+
        jsr CHROUT
        inx
        bne :-
:       ldx #keys_end-keys
        stx NDX
:       lda keys-1,x
        sta KEYD-1,x
        dex
        bne :-
done:   jmp READY

command: .byte $93, $0d, $0d, "load", $22, "*", $22, ","
number: .byte "08,1", $13, 0
keys:   .byte $0d, "run:", $0d
keys_end:

; The host finds these by their distance from the end of the file.
        .word number, get, put, more, overlay, clall, clrch
autorun: .byte 0

image:
.org RESIDENT
        jmp restart
device: .byte 8

; The vectors point here. The return address tells which one it was.
close:  tax
first:  jsr caught
open:   jsr caught
chkin:  jsr caught
ckout:  jsr caught
basin:  jsr caught
bsout:  jsr caught
getin:  jsr caught
load:   jsr caught
save:   jsr caught

; Where the device number is, or 0 for that of open file X; the KERNAL routine - 1
.macro call place, routine
        .byte place
        .word routine-1
.endmacro
FIRST   = <(first+2)            ; the numbers of the calls: this, and each time 3 more
calls:  call 0, $f291
        call DEVICE, $f34a
        call 0, $f20e
        call 0, $f250
        call DFLTN, $f157
        call DFLTO, $f1ca
        call DFLTN, $f13e
        call DEVICE, $f4a5
        call DEVICE, $f5ed

caught: sta rega
        stx regx
        sty regy
        pla
        tax
        pla
        ldy calls-FIRST,x
        beq file
        lda a:$0000,y
check:  cmp device
        beq ours
kernal: lda calls-FIRST+2,x
        pha
        lda calls-FIRST+1,x
        pha
        lda rega
        ldx regx
        ldy regy
        rts

file:   stx number_of_call
        lda regx
        jsr LOOKUP
        php
        lda FAT,x
        ldx number_of_call
        plp
        bne kernal
        beq check

; These need no host: only keep the KERNAL from talking to a drive.
clall:  lda #0
        sta LDTND
clrch:  lda device
        ldx #3
        cmp DFLTO
        bne :+
        stx DFLTO
:       ldx #0
        cmp DFLTN
        bne :+
        stx DFLTN
:       jmp $f333

restart:
        ldx #0                  ; the host sets the vectors
ours:   stx number_of_call
.ifdef ACIA
        sei                     ; the 6551 in VICE loses bytes during an interrupt
.endif
drain:  if_empty :+
        lda USB_DATA            ; left over from an earlier failure
        jmp drain
:       ldy #0
:       lda request,y
        jsr put
        iny
        cpy #6
        bne :-

more:   jsr get
        tax
        ldy #0
:       jsr get
        sta overlay,y
        iny
        dex
        bne :-
        beq overlay

; Get and put change only A. They wait as long as it takes; RUN/STOP+RESTORE ends it.
get:    if_empty get
        lda USB_DATA
        rts

put:
.ifdef ACIA
        pha
:       lda ACIA_BASE+1
        and #$10
        beq :-
        pla
.else
        bit $de09
        bvc put
.endif
        sta USB_DATA
        rts

request: .byte 'K' & $7f, 'F' & $7f
number_of_call: .byte 0
rega:   .byte 0
regx:   .byte 0
regy:   .byte 0
overlay:
.out .sprintf("disk.s: %d bytes for code from the host", RESIDENT+$100-overlay)
.assert RESIDENT+$100-overlay >= 26, error, "too long"
.reloc
        .res $100-(*-image)
