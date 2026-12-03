const std = @import("std");

pub fn badLeak(allocator: std.mem.Allocator) !void {
    const buf = try allocator.alloc(u8, 64);
    buf[0] = 1;
}

pub fn goodFree(allocator: std.mem.Allocator) !void {
    const buf = try allocator.alloc(u8, 64);
    defer allocator.free(buf);
    buf[0] = 1;
}

pub fn badMissingErrdefer(allocator: std.mem.Allocator) ![]u8 {
    const buf = try allocator.alloc(u8, 64);
    try fallibleStep();
    return buf;
}

pub fn goodErrdefer(allocator: std.mem.Allocator) ![]u8 {
    const buf = try allocator.alloc(u8, 64);
    errdefer allocator.free(buf);
    try fallibleStep();
    return buf;
}

fn fallibleStep() !void {}

pub fn badCatchUnreachable() void {
    fallibleStep() catch unreachable;
}

pub fn badPtrCast(raw: *anyopaque) *u32 {
    return @ptrCast(@alignCast(raw));
}

pub fn badUndefinedRead() u32 {
    var val: u32 = undefined;
    return val + 1;
}

pub fn goodUndefinedWrite() u32 {
    var val: u32 = undefined;
    val = 10;
    return val + 1;
}
