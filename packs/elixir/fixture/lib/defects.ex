defmodule Shop.Defects do
  def bad_exec(cmd) do
    :os.cmd(cmd)
    System.shell(cmd)
  end

  def bad_spawn do
    spawn(fn -> :ok end)
  end

  def bad_ets do
    :ets.new(:cache, [:named_table, :public])
  end

  def good_ets do
    :ets.new(:cache, [:named_table, :protected])
  end

  def bad_call(pid) do
    GenServer.call(pid, :ping, :infinity)
  end

  def bad_deser(bin) do
    :erlang.binary_to_term(bin)
  end

  def good_deser(bin) do
    :erlang.binary_to_term(bin, [:safe])
  end

  def bad_raise(msg) do
    raise msg
  end

  def bad_sql(col) do
    fragment("SELECT #{col} FROM orders")
  end

  def good_sql do
    fragment("SELECT id FROM orders")
  end
end
