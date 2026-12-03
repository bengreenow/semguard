require "yaml"

class OrderController
  def bad_rescue
    do_work
  rescue Exception => e
    e.message
  end

  def bad_rescue_nil
    do_work rescue nil
  end

  def bad_sql(id)
    Order.where("id = #{id}")
  end

  def good_sql(id)
    Order.where("id = ?", id)
  end

  def bad_html(input)
    input.html_safe
  end

  def bad_open(path)
    open(path)
  end

  def good_open
    File.open("config.yml")
  end

  def bad_yaml(raw_yaml)
    YAML.load(raw_yaml)
  end

  def good_yaml(raw_yaml)
    YAML.safe_load(raw_yaml)
  end

  def bad_permit(params)
    params.permit!
  end

  def bad_skip_validations(order)
    order.update_column(:status, "paid")
  end
end
