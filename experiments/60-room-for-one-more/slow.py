"""Stands in for a slow database and a slow web server: slow.py port seconds.

Answers every Redis command with PONG and every HTTP request with ok, each
after the given time, for any number of connections at once.
"""

import asyncio
import sys

port, seconds = int(sys.argv[1]), float(sys.argv[2])


async def talk(reader, writer):
    try:
        while first := await reader.readline():
            if first.startswith(b"*"):
                for _ in range(int(first[1:])):
                    await reader.readexactly(int((await reader.readline())[1:]) + 2)
                answer = b"+PONG\r\n"
            else:
                while (await reader.readline()).strip():
                    pass
                answer = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok"
            await asyncio.sleep(seconds)
            writer.write(answer)
            await writer.drain()
    except (ConnectionError, asyncio.IncompleteReadError):
        pass
    finally:
        writer.close()


async def main():
    async with await asyncio.start_server(talk, "127.0.0.1", port, backlog=1024) as server:
        print("ready", flush=True)
        await server.serve_forever()


asyncio.run(main())
