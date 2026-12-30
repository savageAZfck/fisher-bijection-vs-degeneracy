// Generated deterministic per-layer Arm A step kernels.
// step_XX implements layer XX of the per-layer-keyed stack with its own
// 64-bit key theta; the rotation schedule has period 63.

rev host fn step_00(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 8);
    v += rotl(theta, 14);
    return v;
}

rev host fn step_01(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 15);
    v += rotl(theta, 25);
    return v;
}

rev host fn step_02(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 22);
    v += rotl(theta, 36);
    return v;
}

rev host fn step_03(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 29);
    v += rotl(theta, 47);
    return v;
}

rev host fn step_04(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 36);
    v += rotl(theta, 58);
    return v;
}

rev host fn step_05(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 43);
    v += rotl(theta, 6);
    return v;
}

rev host fn step_06(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 50);
    v += rotl(theta, 17);
    return v;
}

rev host fn step_07(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 57);
    v += rotl(theta, 28);
    return v;
}

rev host fn step_08(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 1);
    v += rotl(theta, 39);
    return v;
}

rev host fn step_09(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 8);
    v += rotl(theta, 50);
    return v;
}

rev host fn step_10(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 15);
    v += rotl(theta, 61);
    return v;
}

rev host fn step_11(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 22);
    v += rotl(theta, 9);
    return v;
}

rev host fn step_12(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 29);
    v += rotl(theta, 20);
    return v;
}

rev host fn step_13(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 36);
    v += rotl(theta, 31);
    return v;
}

rev host fn step_14(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 43);
    v += rotl(theta, 42);
    return v;
}

rev host fn step_15(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 50);
    v += rotl(theta, 53);
    return v;
}

rev host fn step_16(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 57);
    v += rotl(theta, 1);
    return v;
}

rev host fn step_17(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 1);
    v += rotl(theta, 12);
    return v;
}

rev host fn step_18(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 8);
    v += rotl(theta, 23);
    return v;
}

rev host fn step_19(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 15);
    v += rotl(theta, 34);
    return v;
}

rev host fn step_20(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 22);
    v += rotl(theta, 45);
    return v;
}

rev host fn step_21(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 29);
    v += rotl(theta, 56);
    return v;
}

rev host fn step_22(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 36);
    v += rotl(theta, 4);
    return v;
}

rev host fn step_23(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 43);
    v += rotl(theta, 15);
    return v;
}

rev host fn step_24(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 50);
    v += rotl(theta, 26);
    return v;
}

rev host fn step_25(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 57);
    v += rotl(theta, 37);
    return v;
}

rev host fn step_26(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 1);
    v += rotl(theta, 48);
    return v;
}

rev host fn step_27(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 8);
    v += rotl(theta, 59);
    return v;
}

rev host fn step_28(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 15);
    v += rotl(theta, 7);
    return v;
}

rev host fn step_29(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 22);
    v += rotl(theta, 18);
    return v;
}

rev host fn step_30(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 29);
    v += rotl(theta, 29);
    return v;
}

rev host fn step_31(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 36);
    v += rotl(theta, 40);
    return v;
}

rev host fn step_32(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 43);
    v += rotl(theta, 51);
    return v;
}

rev host fn step_33(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 50);
    v += rotl(theta, 62);
    return v;
}

rev host fn step_34(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 57);
    v += rotl(theta, 10);
    return v;
}

rev host fn step_35(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 1);
    v += rotl(theta, 21);
    return v;
}

rev host fn step_36(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 8);
    v += rotl(theta, 32);
    return v;
}

rev host fn step_37(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 15);
    v += rotl(theta, 43);
    return v;
}

rev host fn step_38(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 22);
    v += rotl(theta, 54);
    return v;
}

rev host fn step_39(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 29);
    v += rotl(theta, 2);
    return v;
}

rev host fn step_40(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 36);
    v += rotl(theta, 13);
    return v;
}

rev host fn step_41(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 43);
    v += rotl(theta, 24);
    return v;
}

rev host fn step_42(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 50);
    v += rotl(theta, 35);
    return v;
}

rev host fn step_43(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 57);
    v += rotl(theta, 46);
    return v;
}

rev host fn step_44(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 1);
    v += rotl(theta, 57);
    return v;
}

rev host fn step_45(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 8);
    v += rotl(theta, 5);
    return v;
}

rev host fn step_46(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 15);
    v += rotl(theta, 16);
    return v;
}

rev host fn step_47(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 22);
    v += rotl(theta, 27);
    return v;
}

rev host fn step_48(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 29);
    v += rotl(theta, 38);
    return v;
}

rev host fn step_49(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 36);
    v += rotl(theta, 49);
    return v;
}

rev host fn step_50(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 43);
    v += rotl(theta, 60);
    return v;
}

rev host fn step_51(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 50);
    v += rotl(theta, 8);
    return v;
}

rev host fn step_52(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 57);
    v += rotl(theta, 19);
    return v;
}

rev host fn step_53(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 1);
    v += rotl(theta, 30);
    return v;
}

rev host fn step_54(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 8);
    v += rotl(theta, 41);
    return v;
}

rev host fn step_55(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 15);
    v += rotl(theta, 52);
    return v;
}

rev host fn step_56(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 22);
    v += rotl(theta, 63);
    return v;
}

rev host fn step_57(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 29);
    v += rotl(theta, 11);
    return v;
}

rev host fn step_58(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 36);
    v += rotl(theta, 22);
    return v;
}

rev host fn step_59(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 43);
    v += rotl(theta, 33);
    return v;
}

rev host fn step_60(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 50);
    v += rotl(theta, 44);
    return v;
}

rev host fn step_61(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 57);
    v += rotl(theta, 55);
    return v;
}

rev host fn step_62(st: i64, theta: i64) -> i64 {
    var v = st;
    v ^= rotl(theta, 1);
    v += rotl(theta, 3);
    return v;
}

host fn main() -> i64 {
    return 0;
}
