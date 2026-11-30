#nullable disable
//  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY.

namespace Shop;

// ==========
// TODO: fix later
// Previously, we returned the first line.
// var first = lines[0];
// See PR #123 for why.
// A legacy shim for the old clients.
// 🚀 Fast path.

// Helpers

// The total of an order, in cents: tax is added at checkout, and the
// start of the next order resets it.

// A robust, seamless way through.
// The total, as written — not rounded.
public static class Lines
{
    public static int First(int[] lines) => lines[0];

    public static int Count(int[] lines)
    {
        // Count the lines.
        var count = lines.Length;
        return count;
    }

    public static int Priced(int[] lines)
    {
        var total = 0;
        total += lines.Length > 0 ? lines[0] : 0;
        total += lines.Length > 1 ? lines[1] : 0;
        total += lines.Length > 2 ? lines[2] : 0;
        total += lines.Length > 3 ? lines[3] : 0;
        total += lines.Length > 4 ? lines[4] : 0;
        total += lines.Length > 5 ? lines[5] : 0;
        total += lines.Length > 6 ? lines[6] : 0;
        total += lines.Length > 7 ? lines[7] : 0;
        total += lines.Length > 8 ? lines[8] : 0;
        total += lines.Length > 9 ? lines[9] : 0;
        total += lines.Length > 10 ? lines[10] : 0;
        total += lines.Length > 11 ? lines[11] : 0;
        total += lines.Length > 12 ? lines[12] : 0;
        total += lines.Length > 13 ? lines[13] : 0;
        total += lines.Length > 14 ? lines[14] : 0;
        total += lines.Length > 15 ? lines[15] : 0;
        total += lines.Length > 16 ? lines[16] : 0;
        total += lines.Length > 17 ? lines[17] : 0;
        total += lines.Length > 18 ? lines[18] : 0;
        total += lines.Length > 19 ? lines[19] : 0;
        total += lines.Length > 20 ? lines[20] : 0;
        total += lines.Length > 21 ? lines[21] : 0;
        total += lines.Length > 22 ? lines[22] : 0;
        total += lines.Length > 23 ? lines[23] : 0;
        total += lines.Length > 24 ? lines[24] : 0;
        total += lines.Length > 25 ? lines[25] : 0;
        total += lines.Length > 26 ? lines[26] : 0;
        total += lines.Length > 27 ? lines[27] : 0;
        total += lines.Length > 28 ? lines[28] : 0;
        total += lines.Length > 29 ? lines[29] : 0;
        total += lines.Length > 30 ? lines[30] : 0;
        total += lines.Length > 31 ? lines[31] : 0;
        total += lines.Length > 32 ? lines[32] : 0;
        total += lines.Length > 33 ? lines[33] : 0;
        total += lines.Length > 34 ? lines[34] : 0;
        total += lines.Length > 35 ? lines[35] : 0;
        total += lines.Length > 36 ? lines[36] : 0;
        total += lines.Length > 37 ? lines[37] : 0;
        total += lines.Length > 38 ? lines[38] : 0;
        total += lines.Length > 39 ? lines[39] : 0;
        total += lines.Length > 40 ? lines[40] : 0;
        total += lines.Length > 41 ? lines[41] : 0;
        total += lines.Length > 42 ? lines[42] : 0;
        total += lines.Length > 43 ? lines[43] : 0;
        total += lines.Length > 44 ? lines[44] : 0;
        total += lines.Length > 45 ? lines[45] : 0;
        total += lines.Length > 46 ? lines[46] : 0;
        total += lines.Length > 47 ? lines[47] : 0;
        total += lines.Length > 48 ? lines[48] : 0;
        total += lines.Length > 49 ? lines[49] : 0;
        total += lines.Length > 50 ? lines[50] : 0;
        total += lines.Length > 51 ? lines[51] : 0;
        total += lines.Length > 52 ? lines[52] : 0;
        total += lines.Length > 53 ? lines[53] : 0;
        total += lines.Length > 54 ? lines[54] : 0;
        total += lines.Length > 55 ? lines[55] : 0;
        total += lines.Length > 56 ? lines[56] : 0;
        total += lines.Length > 57 ? lines[57] : 0;
        total += lines.Length > 58 ? lines[58] : 0;
        total += lines.Length > 59 ? lines[59] : 0;
        total += lines.Length > 60 ? lines[60] : 0;
        total += lines.Length > 61 ? lines[61] : 0;
        total += lines.Length > 62 ? lines[62] : 0;
        total += lines.Length > 63 ? lines[63] : 0;
        total += lines.Length > 64 ? lines[64] : 0;
        total += lines.Length > 65 ? lines[65] : 0;
        total += lines.Length > 66 ? lines[66] : 0;
        total += lines.Length > 67 ? lines[67] : 0;
        total += lines.Length > 68 ? lines[68] : 0;
        total += lines.Length > 69 ? lines[69] : 0;
        total += lines.Length > 70 ? lines[70] : 0;
        total += lines.Length > 71 ? lines[71] : 0;
        total += lines.Length > 72 ? lines[72] : 0;
        total += lines.Length > 73 ? lines[73] : 0;
        total += lines.Length > 74 ? lines[74] : 0;
        total += lines.Length > 75 ? lines[75] : 0;
        total += lines.Length > 76 ? lines[76] : 0;
        total += lines.Length > 77 ? lines[77] : 0;
        total += lines.Length > 78 ? lines[78] : 0;
        total += lines.Length > 79 ? lines[79] : 0;
        return total;
    }

    public static int Deep(int a)
    {
        if (a > 1)
        {
            if (a > 2)
            {
                if (a > 3)
                {
                    if (a > 4)
                    {
                        if (a > 5)
                        {
                            return 5;
                        }
                    }
                }
            }
        }
        return 0;
    }

    // Grade's `else if`s continue its first `if`: it nests three deep, not six.
    public static string Grade(int score, int[] bonus)
    {
        foreach (var b in bonus)
        {
            if (score + b > 90)
            {
                return "a";
            }
            else if (score + b > 80)
            {
                return "b";
            }
            else if (score + b > 70)
            {
                return "c";
            }
            else if (score + b > 60)
            {
                if (b > 0)
                {
                    return "d+";
                }
            }
        }
        return "f";
    }
}
