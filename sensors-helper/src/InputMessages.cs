// Win32k input-message knowledge, kept free of Win32 calls so the unit
// tests can drive it. Two facts live here:
//
//  1. The keyword set the fob-game session enables for Microsoft-Windows-
//     Win32k. Windows ETW only delivers the message-pump events (63 and
//     friends) when the MessagePump keyword (0x400000) is on; the old
//     0x4800000 set (MessagePumpInternalAndInput | PointerInput) never
//     delivered event 63 at all, which is why input latency always read
//     "—". MessagePumpInternalAndInput (0x800000) is kept because some
//     builds raise the internal input events under it, and PointerInput
//     (0x4000000) covers WM_POINTER*.
//  2. Which Win32k event 63 messages are real user input. Event 63 fires
//     for every message pulled from a pump queue, including WM_TIMER and
//     WM_PAINT noise; pairing those with presents produces meaningless
//     latency, so only keyboard/mouse/pointer messages are counted.
namespace WinperfSensors
{
    static class InputMessages
    {
        public const ulong Win32kKeywords = 0x400000 | 0x800000 | 0x4000000; // MessagePump | MessagePumpInternalAndInput | PointerInput

        // WM_INPUT 0xFF is Raw Input — what 3D games actually read their
        // devices through. WM_KEYDOWN/UP 0x100-0x105 (incl. sys variants),
        // WM_MOUSEFIRST..WM_MOUSELAST 0x200-0x20E (move, wheel, buttons,
        // hwheel), and the pointer messages WM_POINTERUPDATE/DOWN/UP
        // 0x245-0x247.
        public static bool IsUserInput(uint message)
        {
            return message == 0x00FF
                || (message >= 0x0100 && message <= 0x0105)
                || (message >= 0x0200 && message <= 0x020E)
                || (message >= 0x0245 && message <= 0x0247);
        }
    }
}
