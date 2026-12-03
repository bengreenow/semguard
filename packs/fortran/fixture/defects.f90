module bad_no_implicit
contains
  subroutine compute(x)
    real, intent(in) :: x
    if (x == 0.5) then
      y = x + 1.0
    end if
  end subroutine compute
end module bad_no_implicit
