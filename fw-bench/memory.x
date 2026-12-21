/* Generic Cortex-M4F memory layout for size/stack/DWT benchmarking. */
MEMORY
{
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 256K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 64K
}

_estack = ORIGIN(RAM) + LENGTH(RAM);

ENTRY(reset)

SECTIONS
{
    .vector_table ORIGIN(FLASH) :
    {
        LONG(_estack);
        KEEP(*(.vector_table.reset_vector));
    } > FLASH

    .text :
    {
        *(.text .text.*);
    } > FLASH

    .rodata :
    {
        *(.rodata .rodata.*);
        . = ALIGN(4);
    } > FLASH

    .data : AT (ADDR(.rodata) + SIZEOF(.rodata))
    {
        *(.data .data.*);
        . = ALIGN(4);
    } > RAM

    .bss (NOLOAD) :
    {
        *(.bss .bss.*);
        *(COMMON);
        . = ALIGN(4);
    } > RAM

    /DISCARD/ :
    {
        *(.ARM.exidx .ARM.exidx.*);
        *(.ARM.extab .ARM.extab.*);
        *(.eh_frame .eh_frame.*);
    }
}
