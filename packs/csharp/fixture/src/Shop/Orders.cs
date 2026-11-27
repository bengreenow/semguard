using System;
using System.Net.Http;
using System.Runtime.Serialization.Formatters.Binary;
using System.Threading;
using System.Threading.Tasks;

namespace Shop;

public interface IOrders
{
    Task<int> CountAsync(CancellationToken cancellationToken);
}

public interface IPrices
{
    int Price(int line);
}

public sealed class Orders : IOrders
{
    private readonly object _gate = new();

    public async Task<int> CountAsync(CancellationToken cancellationToken)
    {
        await Task.Delay(1, cancellationToken);
        return 1;
    }

    public async Task<int> TotalAsync()
    {
        return await CountAsync(CancellationToken.None);
    }

    public async void Refresh()
    {
        await Task.Yield();
    }

    public async void OnClick(object sender, EventArgs e)
    {
        await Task.Yield();
    }

    public async void OnChanged(object? sender, ChangedEventArgs<int>? e)
    {
        await Task.Yield();
    }

    public int Blocking()
    {
        var count = CountAsync(CancellationToken.None).Result;
        CountAsync(CancellationToken.None).Wait();
        return count + CountAsync(CancellationToken.None).GetAwaiter().GetResult();
    }

    public void Swallow()
    {
        try { Run(); } catch { }
        try { Run(); } catch (Exception ex) { throw ex; }
        try { Run(); } catch (InvalidOperationException) { throw; }
        try { Run(); } catch (Exception ex) when (ex is TimeoutException) { throw; }
    }

    public string Describe(string? note, dynamic extra)
    {
        if (note == null) { return ""; }
        if (note is null) { return ""; }
        Console.WriteLine(note);
        Thread.Sleep(10);
        var at = DateTime.Now;
        var client = new HttpClient();
        var formatter = new BinaryFormatter();
        lock (this) { }
        lock (_gate) { }
        Task.Run(() => 1).ContinueWith(task => task.Result);
        goto done;
    done:
        return note!.Trim() + at + client + formatter + extra;
    }

#pragma warning disable CS0618
    [System.Diagnostics.CodeAnalysis.SuppressMessage("Style", "IDE0060")]
    private static void Run() { }
#pragma warning restore CS0618

#if false // HAVE_OLD_CODE
    private static void Old() { }
#endif
}

public sealed class Prices : IPrices
{
    public int Price(int line) => line;
}

public sealed class Discounts : IPrices
{
    public int Price(int line) => line / 2;
}
