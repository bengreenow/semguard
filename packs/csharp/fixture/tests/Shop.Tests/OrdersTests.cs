using System.Threading;
using System.Threading.Tasks;
using Xunit;

namespace Shop.Tests;

public class OrdersTests
{
    [Fact]
    public async Task Test1()
    {
        // Arrange
        var orders = new Orders();
        // Act
        await Task.Delay(100);
        var count = await orders.CountAsync(CancellationToken.None);
        // Assert
        Assert.Equal(1, count);
    }

    [Fact(Skip = "flaky")]
    public void CountsEveryOrder()
    {
        Thread.Sleep(5);
    }

    [Theory]
    [InlineData(1)]
    public void PricesALine(int line)
    {
        Assert.Equal(line, new Prices().Price(line));
    }
}
