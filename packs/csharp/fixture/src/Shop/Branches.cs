namespace Shop;

public static class Branches
{
    static int G() => 1;

    public static int Check(int x, int y)
    {
        if (x > 0) { G(); } else { G(); }
        if (x > 0) { G(); } else { y = 1; }
        if (x > 0) { G(); } else if (y > 0) { G(); }
        var z = x > 0 ? 1 : 1;
        while (x > 0); { G(); }
        if (true) { G(); }
        if (x > 0) { G(); }
        while (false) { G(); }
        while (true) { G(); break; }
        return z;
        G();
    }
}
