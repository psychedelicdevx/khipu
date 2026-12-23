import sys

source = open("writers.kp").read()


def swap(old, new):
    global source
    assert source.count(old) == 1, old
    source = source.replace(old, new)


swap(
    "fn write_url(url: Url) -> string {",
    """fn is_plain(text: string) -> bool {
    return text.chars().all(fn(c: string) -> bool { return unreserved.contains(c) })
}

fn write_url(url: Url) -> string
    requires is_plain(url.scheme) && is_plain(url.host)
{""",
)
swap(
    "    requires seconds >= 0 && seconds == seconds.floor()\n{\n",
    "    requires seconds >= 0 && seconds < 253402300800 && seconds == seconds.floor()\n{\n    let seconds = seconds + 0\n",
)
sys.stdout.write(source)
