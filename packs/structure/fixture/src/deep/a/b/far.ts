import { helper1 } from "../../../utils";
import { total } from "../../../order_old";
import { routes } from "../../routes_v2";

export const deep = () => helper1() + total() + routes().length;
