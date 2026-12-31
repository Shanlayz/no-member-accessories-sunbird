#!/usr/bin/env python3
"""Exercise Phoenix's Windows user decoder and cache merge on synthetic users.

No Discord process, account, network request, message content or real profile is
used. The two supported binaries have explicitly located routine addresses.
Requires the Unicorn 2.1.4 Python package; see no-member-accessories-lite/README.md.
"""

import argparse
import json
import struct
from collections import deque
from pathlib import Path

from unicorn import UC_ARCH_X86, UC_HOOK_BLOCK, UC_HOOK_CODE, UC_HOOK_MEM_UNMAPPED, UC_MODE_64, Uc
from unicorn import x86_const as x

BASE = 0x140000000
STACK = 0x1800000
STOP = 0x1F00000
BUFFER = 0x1100000
EVENT = 0x1200000
STORE = 0x1400000
RESULT = 0x1600000
ROW = RESULT + 0x2000
OUTPUT = RESULT + 0x4000

USER = {"id": "123456789012345678", "username": "sample", "discriminator": "0", "avatar": "a_face"}
VISIBLE = {
    "primary_guild": {
        "identity_guild_id": "987654321098765432",
        "identity_enabled": True,
        "tag": "TAG",
        "badge": "abc",
    },
    "collectibles": {
        "nameplate": {"sku_id": "1234", "asset": "plate", "label": "test", "palette": "crimson"}
    },
}
DISABLED = {"identity_enabled": False}


class Phoenix:
    """A minimal Windows x86-64 harness around two pure client-store routines."""

    def __init__(self, path: Path, previous: bool) -> None:
        self.path = path
        self.image = path.open("rb")
        header = self.image.read(0x800)
        pe = struct.unpack_from("<I", header, 0x3C)[0]
        self.sections = [
            struct.unpack_from("<IIII", header, pe + 264 + 40 * index + 8)
            for index in range(struct.unpack_from("<H", header, pe + 6)[0])
        ]
        self.parse_address = 0x14CE1A200 if previous else 0x14CE1BF70
        self.merge_address = 0x14CD135A0 if previous else 0x14CD15310
        self.lookup_address = 0x14CA96C20 if previous else 0x14CA98990
        self.notify_address = 0x14CD14A90 if previous else 0x14CD16800
        self.heap = 0x1900000
        self.recent = deque(maxlen=14)
        self.machine = Uc(UC_ARCH_X86, UC_MODE_64)
        self.machine.mem_map(0x1000000, 0x1000000)
        self.machine.reg_write(x.UC_X86_REG_GS_BASE, 0x1000000)
        self.write_ptr(0x1000058, 0x1000100)
        self.write_ptr(0x1000100, 0x1001000)
        self.machine.hook_add(UC_HOOK_MEM_UNMAPPED, self.page)
        self.machine.hook_add(UC_HOOK_BLOCK, lambda _u, address, _n, _d: self.recent.append(address))
        self.stub(0x140001C30, lambda *_: None)
        self.stub(0x1469901C0, self.allocate)
        self.stub(0x146990220, lambda *_: None)
        self.stub(0x153C2D4F0 if previous else 0x153C32D70, self.copy)
        self.stub(0x153C2D3F0 if previous else 0x153C32C70, self.compare)
        self.stub(0x15390D400 if previous else 0x153912C80, lambda *_: None)
        self.stub(self.lookup_address, self.lookup)
        self.stub(0x14CB99BA0 if previous else 0x14CB9B910, lambda *_: None)
        self.stub(0x14CD7CFD0 if previous else 0x14CD7ED40, lambda *_: None)
        self.stub(self.notify_address, self.notify)
        self.write_ptr(STORE + 0x3AB8, ROW, 1)
        self.write_ptr(STORE + 0x3870, 2)

    def read_ptr(self, address: int, size: int = 8) -> int:
        return int.from_bytes(self.machine.mem_read(address, size), "little")

    def write_ptr(self, address: int, *values: int) -> None:
        self.machine.mem_write(address, struct.pack("<" + "Q" * len(values), *values))

    def page(self, machine: Uc, _access: int, address: int, _size: int, _value: int, _data: object) -> bool:
        start = address & ~4095
        for virtual, rva, length, offset in self.sections:
            distance = start - BASE - rva
            if 0 <= distance < max(virtual, length):
                machine.mem_map(start, 4096)
                if distance < length:
                    self.image.seek(offset + distance)
                    machine.mem_write(start, self.image.read(min(4096, length - distance)))
                return True
        print(f"Unmapped {address:#x} at {machine.reg_read(x.UC_X86_REG_RIP):#x}")
        return False

    def stub(self, address: int, action) -> None:
        def handler(machine: Uc, _address: int, _size: int, _data: object) -> None:
            stack = machine.reg_read(x.UC_X86_REG_RSP)
            args = [
                machine.reg_read(register)
                for register in (x.UC_X86_REG_RCX, x.UC_X86_REG_RDX, x.UC_X86_REG_R8)
            ]
            result = action(*args)
            if result is not None:
                machine.reg_write(x.UC_X86_REG_RAX, result)
            machine.reg_write(x.UC_X86_REG_RIP, self.read_ptr(stack))
            machine.reg_write(x.UC_X86_REG_RSP, stack + 8)

        self.machine.hook_add(UC_HOOK_CODE, handler, begin=address, end=address)

    def allocate(self, size: int, *_args: int) -> int:
        destination = self.heap
        self.heap += (size + 31) & ~15
        assert self.heap < STOP
        return destination

    def compare(self, left: int, right: int, size: int) -> int:
        a, b = self.machine.mem_read(left, size), self.machine.mem_read(right, size)
        return (a > b) - (a < b)

    def copy(self, destination: int, source: int, size: int) -> int:
        self.machine.mem_write(destination, bytes(self.machine.mem_read(source, size)))
        return destination

    def call(self, address: int, *args: int) -> None:
        self.machine.reg_write(x.UC_X86_REG_RSP, STACK - 8)
        self.write_ptr(STACK - 8, STOP)
        for register, value in zip(
            (x.UC_X86_REG_RCX, x.UC_X86_REG_RDX, x.UC_X86_REG_R8, x.UC_X86_REG_R9), args
        ):
            self.machine.reg_write(register, value)
        try:
            self.machine.emu_start(address, STOP, count=3_000_000)
            assert self.machine.reg_read(x.UC_X86_REG_RIP) == STOP
        except Exception:
            print("Recent blocks:", [hex(address) for address in self.recent])
            raise

    def parse(self, author: dict, destination: int = RESULT) -> int:
        event = {"id": "0", "channel_id": "0", "author": author}
        raw = json.dumps(event, separators=(",", ":")).encode()
        self.machine.mem_write(BUFFER, raw)
        self.write_ptr(EVENT + 16, BUFFER, len(raw))
        self.machine.mem_write(destination, bytes(0x1000))
        self.call(self.parse_address, destination, EVENT)
        assert self.read_ptr(destination) != 2, f"Phoenix rejected synthetic user: {author}"
        return destination + 0x20

    def lookup(self, table: int, key: int, _unused: int) -> int:
        if table == STORE + 0x3A90 and self.read_ptr(key) == self.read_ptr(ROW + 40):
            self.machine.reg_write(x.UC_X86_REG_RDX, 0)
            return 1
        return 0

    def notify(self, destination: int, person: int, _unused: int) -> None:
        assert destination == STORE
        self.copy(OUTPUT, person, 0x90)

    def merge(self, fields: dict) -> tuple[bool, bool]:
        self.copy(ROW, self.parse(USER | VISIBLE, RESULT + 0x1000), 0x90)
        self.write_ptr(ROW + 128, self.read_ptr(ROW + 128) & ~65535)
        self.copy(OUTPUT, ROW, 0x90)
        person = self.parse(fields)
        self.call(self.merge_address, STORE, person, 0, 0)
        assert self.read_ptr(OUTPUT + 40) == int(USER["id"])
        assert bytes(self.machine.mem_read(self.read_ptr(OUTPUT + 24) + 16, 6)) == b"sample"
        plate, guild = self.read_ptr(OUTPUT + 0x68), self.read_ptr(OUTPUT + 0x78)
        return bool(plate and self.read_ptr(plate) != 2), bool(guild and self.read_ptr(guild + 64, 1))


def verify(path: Path, previous: bool) -> None:
    phoenix = Phoenix(path, previous)
    user_id = USER["id"]
    cases = [
        ({"id": user_id}, (True, True), "an unrelated sparse update keeps cached cosmetics"),
        (
            {"id": user_id, "primary_guild": None, "collectibles": {"nameplate": None}},
            (False, True),
            "null clears the nameplate but restores the cached clan tag",
        ),
        (
            {"id": user_id, "primary_guild": DISABLED, "collectibles": {"nameplate": None}},
            (False, False),
            "disabled identity and a null nameplate clear both selected cosmetics",
        ),
        (
            {"id": user_id, "primary_guild": DISABLED, "collectibles": {}},
            (False, False),
            "an empty collectibles object also clears the nameplate",
        ),
    ]
    for fields, expected, description in cases:
        actual = phoenix.merge(fields)
        assert actual == expected, f"{description}: expected {expected}, got {actual}"
        print(f"PASS {description}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--current", type=Path, required=True, help="Phoenix 2.0.102170 Discord.exe")
    parser.add_argument("--previous", type=Path, required=True, help="Phoenix 2.0.101989 Discord.exe")
    args = parser.parse_args()
    for path, previous in ((args.current, False), (args.previous, True)):
        print(f"Testing {path} ({'2.0.101989' if previous else '2.0.102170'})")
        verify(path, previous)
    print("All Phoenix cache-merge regressions passed.")


if __name__ == "__main__":
    main()
