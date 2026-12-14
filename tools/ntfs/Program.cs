using DiscUtils;
using DiscUtils.Ntfs;
using System.Text;

const int Capacity = 128 * 1024 * 1024;
byte[] storage = new byte[Capacity];
using var buffer = new MemoryStream(storage);
using var source = new BinaryReader(Console.OpenStandardInput());
using (var fs = NtfsFileSystem.Format(buffer, "PROJECTS", Geometry.FromCapacity(Capacity), 0, Capacity / 512))
{
    fs.CreateDirectory("TOOLS");
    foreach (string name in new[] { "ALPHA.EXE", "BRAVO.EXE" })
    {
        int count = source.ReadInt32();
        if (count < 1 || count > 4 * 1024 * 1024)
            throw new InvalidDataException("Unexpected test program length");
        byte[] bytes = source.ReadBytes(count);
        if (bytes.Length != count)
            throw new EndOfStreamException();
        using var file = fs.OpenFile(@"TOOLS\" + name, FileMode.CreateNew, FileAccess.Write);
        file.Write(bytes);
    }

    void Note(string name, string text)
    {
        using var note = fs.OpenFile(@"TOOLS\" + name, FileMode.CreateNew, FileAccess.Write);
        note.Write(Encoding.UTF8.GetBytes(text));
    }

    Note("Café.txt", "This small text lives in an NTFS file record.\n");
    Note("Hidden.txt", "This is hidden.\n");
    fs.SetAttributes(@"TOOLS\Hidden.txt", FileAttributes.Hidden | FileAttributes.Archive);

    for (int i = 1; i <= 70; i++)
        Note($"Project notes {i:D2}.txt", $"NTFS directory item {i}.\n");
}
using var output = Console.OpenStandardOutput();
output.Write(storage);
