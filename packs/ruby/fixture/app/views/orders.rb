def render_orders(orders)
  orders.each do |order|
    order.customer.name
  end
end
