DefinitionBlock ("", "SSDT", 2, "MCD", "FANTEST", 1)
{
    Scope (\_SB) {
        Device (INOU) {
            Name (_HID, "INOU0000")
            Name (CNT0, Zero)
            Method (_STA, 0) { Return (0x0F) }
            Name (_CRS, ResourceTemplate () {
                Memory32Fixed (ReadWrite, 0xD3100000, 0x1000)
            })
            Method (MMRW, 4, Serialized) {
                If (Arg1 || Arg2 || Arg3) { Return (Ones) }
                Subtract (Arg0, 0xD3100000, Local0)
                If (Local0 == 0x464) {
                    Increment (CNT0)
                    If (CNT0 == 2) { Return (8) }
                    Return (7)
                }
                If (Local0 == 0x465) { Return (0xEA) }
                If (Local0 == 0x46C) { Return (8) }
                If (Local0 == 0x46D) { Return (0x0F) }
                If (Local0 == 0x46B) { Return (0x55) }
                If (Local0 == 0x751) { Return (0x10) }
                If (Local0 == 0x75B) { Return (56) }
                If (Local0 == 0x75C) { Return (71) }
                If (Local0 == 0x44F) { Return (0x100) } // invalid byte
                If (Local0 == 0x782) { Return (0x0C) }
                If (Local0 == 0x78E) { Return (0x40) }
                If (Local0 == 0x7C5) { Return (0x20) }
                If (Local0 == 0x7C6) { Return (0x03) }
                If (LAnd (LGreaterEqual (Local0, 0xD3100F00),
                          LLessEqual (Local0, 0xD3100F5F))) { Return (Zero) }
                Return (Ones)
            }
            Method (ECRR, 1, NotSerialized) {
                Add (0xD3100000, Arg0, Local0)
                Store (MMRW (Local0, Zero, Zero, Zero), Local1)
                Return (Local1)
            }
            Name (ECMA, 0xD3100000)
            Name (ECMS, 0x1000)
            OperationRegion (ECMG, SystemMemory, ECMA, ECMS)
            Field (ECMG, ByteAcc, Lock, Preserve) {
                Offset (0x44F), VGAT, 8,
                Offset (0x460), FFAN, 4,
                Offset (0x468), SDAN, 4,
                Offset (0x751), , 4, TBME, 1, , 2, UFME, 1
            }
        }
    }
}
