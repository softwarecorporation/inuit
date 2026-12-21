const std = @import("std");

// Compact companion JSON only. A container's next link points to its parent
// until it closes, then skips the entire subtree during field lookup.
const Token = struct { text: []const u8, next: usize };
const Document = struct {
    tokens: [64]Token = undefined,

    fn parse(self: *Document, src: []const u8) error{Invalid}!void {
        var parent: usize = self.tokens.len;
        var count: usize = 0;
        var i: usize = 0;
        while (i < src.len) {
            const c = src[i];
            i += 1;
            if (c == ':' or c == ',') continue;
            if (c == '}' or c == ']') {
                if (parent == self.tokens.len) return error.Invalid;
                const closed = &self.tokens[parent];
                parent = closed.next;
                closed.next = count;
                continue;
            }
            if (count == self.tokens.len) return error.Invalid;
            const token = &self.tokens[count];
            count += 1;
            switch (c) {
                '{', '[' => {
                    token.* = .{ .text = "", .next = parent };
                    parent = count - 1;
                },
                '"' => {
                    const start = i;
                    while (i < src.len and src[i] != '"') i += 1;
                    if (i == src.len) return error.Invalid;
                    token.* = .{ .text = src[start..i], .next = count };
                    i += 1;
                },
                '0'...'9' => {
                    const start = i - 1;
                    while (i < src.len and std.ascii.isDigit(src[i])) i += 1;
                    token.* = .{ .text = src[start..i], .next = count };
                },
                else => return error.Invalid,
            }
        }
        if (count == 0 or parent != self.tokens.len) return error.Invalid;
    }

    fn field(self: *const Document, object: usize, key: []const u8) error{Invalid}!usize {
        var i = object + 1;
        while (i + 1 < self.tokens[object].next) : (i = self.tokens[i + 1].next) {
            if (std.mem.eql(u8, self.tokens[i].text, key)) return i + 1;
        }
        return error.Invalid;
    }
};

const Output = struct {
    bytes: []u8,
    used: usize = 0,

    fn append(self: *Output, text: []const u8) error{Full}!void {
        if (text.len > self.bytes.len - self.used) return error.Full;
        @memcpy(self.bytes[self.used..][0..text.len], text);
        self.used += text.len;
    }
};

fn resolve(src: []const u8, dst: []u8) !usize {
    var doc: Document = .{};
    try doc.parse(src);
    var out: Output = .{ .bytes = dst };
    for ([_][]const u8{ "title", "subtitle", "linkStatus", "itemsTitle" }) |key| {
        try out.append(doc.tokens[try doc.field(0, key)].text);
    }
    const items = try doc.field(0, "items");
    var item = items + 1;
    while (item < doc.tokens[items].next) : (item = doc.tokens[item].next) {
        try out.append("choose:");
        for ([_][]const u8{ "id", "label", "tag" }) |key| {
            try out.append(doc.tokens[try doc.field(item, key)].text);
        }
    }
    const log = try doc.field(0, "log");
    var entry = log + 1;
    while (entry < doc.tokens[log].next) : (entry = doc.tokens[entry].next) {
        for ([_][]const u8{ "caption", "json" }) |key| {
            try out.append(doc.tokens[try doc.field(entry, key)].text);
        }
    }
    return out.used;
}

export fn zig_data(src: [*]const u8, len: usize, dst: [*]u8, cap: usize) usize {
    return resolve(src[0..len], dst[0..cap]) catch 0;
}
