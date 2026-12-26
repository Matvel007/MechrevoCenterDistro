DefinitionBlock ("", "SSDT", 2, "MCD", "FANTEST", 1)
{
    Scope (\_SB) {
        Device (INOU) {
            Name (_HID, "INOU0000")
            Name (CNT0, Zero)
            Name (TBUF, Buffer (0x60) {})
            Name (CREG, Buffer (0x800) {})
            Name (SPLT, 0x20)
            Name (ENLA, 0x03)
            Name (MODE, 0x10)
            Name (FAIL, One)
            Name (BERR, One)
            Name (WKEY, Zero)
            Method (_STA, 0) { Return (0x0F) }
            Name (_CRS, ResourceTemplate () {
                Memory32Fixed (ReadWrite, 0xD3100000, 0x1000)
            })
            Method (MMRW, 4, Serialized) {
                Subtract (Arg0, 0xD3100000, Local0)
                If (Arg1) { Return (WRIT (Local0, Arg3)) }
                If (Local0 == 0x464) {
                    Increment (CNT0)
                    If (CNT0 == 2) { Return (8) }
                    Return (7)
                }
                If (Local0 == 0x465) { Return (0xEA) }
                If (Local0 == 0x46C) { Return (8) }
                If (Local0 == 0x46D) { Return (0x0F) }
                If (Local0 == 0x46B) { Return (0x55) }
                If (Local0 == 0x751) { Return (MODE) }
                If (Local0 == 0x765) { Return (0x20) }
                If (Local0 == 0x767) { Return (0x80) }
                If (Local0 == 0x768) { Return (WKEY) }
                If (MODE & 0x40) {
                    If (Local0 == 0x75B) { Return (200) }
                    If (Local0 == 0x75C) {
                        If (BERR) { Return (71) }
                        Return (200)
                    }
                }
                If (Local0 == 0x75B) { Return (56) }
                If (Local0 == 0x75C) { Return (71) }
                If (Local0 == 0x44F) { Return (0x100) } // invalid byte
                If (Local0 == 0x782) { Return (0x0C) }
                If (Local0 == 0x78E) { Return (0x40) }
                If (Local0 == 0x7C5) { Return (SPLT) }
                If (Local0 == 0x7C6) { Return (ENLA) }
                If (LLess (Local0, 0x800)) {
                    Return (DerefOf (Index (CREG, Local0)))
                }
                If (LAnd (LGreaterEqual (Local0, 0xF00),
                          LLess (Local0, 0xF60))) {
                    Return (DerefOf (Index (TBUF, Subtract (Local0, 0xF00))))
                }
                Return (Ones)
            }
            Method (ECRR, 1, NotSerialized) {
                Add (0xD3100000, Arg0, Local0)
                Store (MMRW (Local0, Zero, Zero, Zero), Local1)
                Return (Local1)
            }
            Method (ECRW, 2, NotSerialized) {
                Add (0xD3100000, Arg0, Local0)
                MMRW (Local0, One, Zero, Arg1)
            }
            Method (WRIT, 2, Serialized) {
                Store (Arg0, Local0)
                If (Local0 == 0x767) {
                    If (Arg1 == 0x81) { Xor (WKEY, One, WKEY) }
                    Return (Zero)
                }
                If (Local0 == 0x751) {
                    If ((MODE == 0x40) && (Arg1 == Zero)) { BERR = Zero }
                    MODE = Arg1
                    Return (Zero)
                }
                // First key-driven activation loses CUME. Next activation
                // normalizes the base mode before the first heartbeat.
                If ((Local0 == 0x706) && (MODE == 0xA0)) {
                    If (FAIL) {
                        Store (Zero, Index (CREG, 0x727))
                        FAIL = Zero
                    } Else {
                        MODE = Zero
                    }
                }
                If (Local0 == 0x7C5)
                {
                    SPLT = Arg1
                    Return (Zero)
                }
                If (Local0 == 0x7C6)
                {
                    ENLA = Arg1
                    Return (Zero)
                }
                If (LLess (Local0, 0x800)) {
                    Store (Arg1, Index (CREG, Local0))
                    Return (Zero)
                }
                If (LAnd (LGreaterEqual (Local0, 0xF00),
                          LLess (Local0, 0xF60))) {
                    Store (Arg1, Index (TBUF, Subtract (Local0, 0xF00)))
                    Return (Zero)
                }
                Return (Ones)
            }
            Name (ECMA, 0xD3100000)
            Name (ECMS, 0x1000)
            OperationRegion (ECMG, SystemMemory, ECMA, ECMS)
            Field (ECMG, ByteAcc, Lock, Preserve) {
                Offset (0x44F), VGAT, 8,
                Offset (0x460), FFAN, 4,
                Offset (0x468), SDAN, 4,
                Offset (0x727), , 6, CUME, 1,
                Offset (0x751), , 4, TBME, 1, , 2, UFME, 1
            }
            Method (PMSC, 0, NotSerialized) {
                If (CUME) { Return (3) }
                If ((TBME == Zero) && (UFME == Zero)) { Return (0) }
                If ((TBME == One) && (UFME == Zero)) { Return (1) }
                If ((TBME == Zero) && (UFME == One)) { Return (2) }
                Return (Ones)
            }
        }
    }
}
