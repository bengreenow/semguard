using { /Fortnite.com/Devices }
using { /Verse.org/Simulation }

var GlobalScore:int = 0

score_manager<public> := class(creative_device):
    Placeholder():void = {}

    OnBegin<override>()<suspends>:void =
        # TODO: fix later
        Print("starting")
        spawn { TickLoop() }

    TickLoop()<suspends>:void =
        loop:
            Sleep(0.0)
            Err("unexpected state")

    DeeplyNested(A:logic, B:logic, C:logic, D:logic, E:logic):int =
        if (A?):
            if (B?):
                if (C?):
                    if (D?):
                        if (E?):
                            return 1
        0
