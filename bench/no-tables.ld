/* For a program on Linux with `panic = "abort"`: it leaves out the tables for unwinding, which nobody reads then. */
SECTIONS { /DISCARD/ : { *(.eh_frame) *(.gcc_except_table*) } } INSERT AFTER .rodata;
