"""Drive Sway's virtual keyboard. The nested X11 keyboard resets the group on each key."""
import itertools
import os
import socket
import struct

sock = socket.socket(socket.AF_UNIX)
sock.settimeout(5)
sock.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))


def send(obj, opcode, *args, fd=None):
    packet = struct.pack('IHH' + 'I' * len(args), obj, opcode, 8 + len(args) * 4, *args)
    control = [] if fd is None else [(socket.SOL_SOCKET, socket.SCM_RIGHTS, struct.pack('i', fd))]
    if sock.sendmsg([packet], control) != len(packet):
        raise RuntimeError('short Wayland write')


globals_by_name = {}


def sync(callback):
    send(1, 0, callback)
    while True:
        obj, opcode, size = struct.unpack('IHH', sock.recv(8, socket.MSG_WAITALL))
        body = sock.recv(size - 8, socket.MSG_WAITALL) if size > 8 else b''
        if obj == callback:
            return
        if obj == 1 and opcode == 0:
            raise RuntimeError(body)
        if obj == 2 and opcode == 0:
            # Reuse the registry name and padded interface string for bind.
            length, = struct.unpack_from('I', body, 4)
            interface = body[8:8 + length - 1]
            globals_by_name[interface] = body[:-4]


send(1, 1, 2)
sync(3)
for target, interface in enumerate([b'wl_seat', b'zwp_virtual_keyboard_manager_v1'], 4):
    args = globals_by_name[interface]
    send(2, 0, *struct.unpack('I' * (len(args) // 4), args), 1, target)
send(5, 0, 4, 6)  # create_virtual_keyboard(seat, keyboard)
keymap = b'''xkb_keymap {
 xkb_keycodes { include "evdev+aliases(qwerty)" };
 xkb_types { include "complete" };
 xkb_compatibility { include "complete" };
 xkb_symbols { include "pc+us+fr:2+de:3+es:4+level3(ralt_switch)" };
};\0'''
fd = os.memfd_create('groups')
os.write(fd, keymap)
os.lseek(fd, 0, 0)
send(6, 0, 1, len(keymap), fd=fd)
os.close(fd)
timestamps = itertools.count()


def tap(code, group, mods=0, lock=0):
    send(6, 2, mods, 0, lock, group)
    send(6, 1, next(timestamps), code, 1)
    send(6, 1, next(timestamps), code, 0)


# Physical semicolon, first plain then shifted in each group.
for group in range(4):
    tap(39, group)
    tap(39, group, 1)
# Right Alt selects the French Q key's third and fourth levels. Its
# physical press and release must not leak an Alt shortcut modifier.
send(6, 2, 0, 0, 0, 1)
send(6, 1, next(timestamps), 100, 1)
tap(16, 1, 128)
tap(16, 1, 129)
send(6, 1, next(timestamps), 100, 0)
# Caps Lock spans a group change, then Shift inverts it.
tap(16, 0, lock=2)
tap(16, 1, lock=2)
tap(16, 1, 1, 2)
# Leave a French dead circumflex pending and return to US Q.
tap(26, 1)
tap(16, 0)
sync(7)
