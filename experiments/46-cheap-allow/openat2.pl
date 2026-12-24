use strict; use Fcntl;
print `uname -r`;
mkdir "/tmp/g"; mkdir "/tmp/o"; mkdir "/tmp/g/d";
for my $f ("/tmp/g/d/f", "/tmp/o/f") { open(my $h, ">", $f); print $h "text of $f\n"; close $h }
symlink("../o", "/tmp/g/l"); symlink("d/f", "/tmp/g/last"); symlink("../o/none", "/tmp/g/dangling");
sub ask { my ($path, $flags, $mode) = @_;
  my $how = pack("QQQ", $flags | 0x80000, $mode, 4); my $name = "$path\0";
  my $fd = syscall(437, -100, $name, $how, 24);
  my $said = $fd >= 0 ? "opened" : "error " . ($!+0) . " $!";
  if ($fd >= 0 && $flags == 0) { open(my $h, "<&=", $fd); my $line = <$h>; $said .= ", " . ($line // "nothing") } else { $said .= "\n" }
  $said .= "\n" unless $said =~ /\n$/; printf "%-22s %-8o %s", $path, $flags, $said }
my $arch = `uname -m`; print $arch;
ask($_, 0, 0) for ("/tmp/g/d/f", "/tmp/g/l/f", "/tmp/g/last", "/tmp/g/dangling", "/tmp/g/gone", "/tmp/g/d/f/", "/proc/self/exe", "/proc/self/root/tmp/o/f");
ask($_, 1|0100|01000, 0666) for ("/tmp/g/new", "/tmp/g/l/new", "/tmp/g/dangling", "/tmp/g/last");
ask($_, 1|0100|02000, 0666) for ("/tmp/g/new", "/tmp/g/l/f");
ask($_, 010000000, 0) for ("/tmp/g/d/f", "/tmp/g/l/f");
print -e "/tmp/o/new" ? "WRITTEN OUTSIDE\n" : "nothing new outside\n"; print `cat /tmp/o/f /tmp/g/d/f`;
