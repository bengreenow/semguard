module Defects

nonconst_scale = 2.5
const GOOD_SCALE = 2.5

function scale_val(x)
    return x * nonconst_scale
end

function Base.length(x::Int)
    return x + 1
end

end
