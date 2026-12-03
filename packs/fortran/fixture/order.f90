module shop_order
  implicit none
contains
  subroutine compute(a, b, c, d, e)
    logical, intent(in) :: a, b, c, d, e
    integer :: shared_val
    common /blk/ shared_val
    ! TODO: fix later
    print *, shared_val
    if (a) then
      if (b) then
        if (c) then
          if (d) then
            if (e) then
              goto 10
            end if
          end if
        end if
      end if
    end if
10  stop 1
  end subroutine compute
end module shop_order
