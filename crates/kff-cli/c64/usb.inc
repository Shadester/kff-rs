; The USB port of the cartridge, for the programs here except term.s.
; With --asm-define ACIA it is a 6551 at $de00 instead, to test in VICE.

.ifdef ACIA
USB_DATA = $de00
.else
USB_DATA = $de0a
.endif

.macro usb_init
.ifdef ACIA
        sta $de01               ; reset
        lda #$0b
        sta $de02
        lda #$1f                ; 19200 baud: 513 cycles for each byte, so no KERNAL
                                ; interrupt may run while bytes arrive
        sta $de03
.endif
.endmacro

; Clear the screen, with the text colour everywhere: KERNAL revision 2 fills the colours
; with the background, so text that is stored there would be invisible. Changes A, X, Y.
.macro clear_screen
        jsr $e544
        lda $0286
        ldx #0
:       sta $d800,x
        sta $d900,x
        sta $da00,x
        sta $db00,x
        inx
        bne :-
.endmacro

; Branch if a byte has arrived. Changes A.
.macro if_received target
.ifdef ACIA
        lda $de01
        and #$08
        bne target
.else
        bit $de09
        bmi target
.endif
.endmacro

; Branch if no byte has arrived. Changes A.
.macro if_empty target
.ifdef ACIA
        lda $de01
        and #$08
        beq target
.else
        bit $de09
        bpl target
.endif
.endmacro

; Branch if a byte can be sent. Changes A.
.macro if_sendable target
.ifdef ACIA
        lda $de01
        and #$10
        bne target
.else
        bit $de09
        bvs target
.endif
.endmacro
