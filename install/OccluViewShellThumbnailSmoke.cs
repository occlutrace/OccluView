// COM harness for the Windows Shell thumbnail smoke test.
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;

public static class OccluViewShellThumbnailSmoke
{
    [StructLayout(LayoutKind.Sequential)]
    public struct SIZE
    {
        public int cx;
        public int cy;
    }

    [Flags]
    public enum SIIGBF : uint
    {
        RESIZETOFIT = 0x00,
        BIGGERSIZEOK = 0x01,
        THUMBNAILONLY = 0x08
    }

    public enum WTS_ALPHATYPE
    {
        WTSAT_UNKNOWN = 0,
        WTSAT_RGB = 1,
        WTSAT_ARGB = 2
    }

    [Flags]
    public enum WTS_FLAGS : uint
    {
        WTS_EXTRACT = 0x00,
        WTS_FORCEEXTRACTION = 0x04
    }

    [Flags]
    public enum WTS_CACHEFLAGS : uint
    {
        WTS_DEFAULT = 0x00,
        WTS_LOWQUALITY = 0x01,
        WTS_CACHED = 0x02
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BITMAP
    {
        public int bmType;
        public int bmWidth;
        public int bmHeight;
        public int bmWidthBytes;
        public ushort bmPlanes;
        public ushort bmBitsPixel;
        public IntPtr bmBits;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BITMAPINFOHEADER
    {
        public uint biSize;
        public int biWidth;
        public int biHeight;
        public ushort biPlanes;
        public ushort biBitCount;
        public uint biCompression;
        public uint biSizeImage;
        public int biXPelsPerMeter;
        public int biYPelsPerMeter;
        public uint biClrUsed;
        public uint biClrImportant;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct RGBQUAD
    {
        public byte rgbBlue;
        public byte rgbGreen;
        public byte rgbRed;
        public byte rgbReserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BITMAPINFO
    {
        public BITMAPINFOHEADER bmiHeader;
        public RGBQUAD bmiColors;
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b")]
    public interface IShellItemImageFactory
    {
        void GetImage(SIZE size, SIIGBF flags, out IntPtr phbm);
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("b7d14566-0509-4cce-a71f-0a554233bd9b")]
    public interface IInitializeWithFile
    {
        void Initialize([MarshalAs(UnmanagedType.LPWStr)] string pszFilePath, uint grfMode);
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("b824b49d-22ac-4161-ac8a-9916e8fa3f7f")]
    public interface IInitializeWithStream
    {
        void Initialize(IStream pstream, uint grfMode);
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("7F73BE3F-FB79-493C-A6C7-7EE14E245841")]
    public interface IInitializeWithItem
    {
        void Initialize(IShellItem psi, uint grfMode);
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE")]
    public interface IShellItem
    {
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("091162a4-bc96-411f-aae8-c5122cd03363")]
    public interface ISharedBitmap
    {
        void GetSharedBitmap(out IntPtr phbm);
        void GetSize(out SIZE size);
        void GetFormat(out WTS_ALPHATYPE alphaType);
        void InitializeBitmap(IntPtr bitmap, WTS_ALPHATYPE alphaType);
        void Detach(out IntPtr phbm);
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("f676c15d-596a-4ce2-8234-33996f445db1")]
    public interface IThumbnailCache
    {
        void GetThumbnail(
            IShellItem shellItem,
            uint requestedSize,
            WTS_FLAGS flags,
            out ISharedBitmap thumbnail,
            out WTS_CACHEFLAGS cacheFlags,
            IntPtr thumbnailId);
    }

    [ComImport]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    [Guid("e357fccd-a995-4576-b01f-234630154e96")]
    public interface IThumbnailProvider
    {
        void GetThumbnail(uint cx, out IntPtr phbmp, out WTS_ALPHATYPE pdwAlpha);
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    private static extern void SHCreateItemFromParsingName(
        [MarshalAs(UnmanagedType.LPWStr)] string path,
        IntPtr bindContext,
        [In] ref Guid riid,
        [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory item);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, EntryPoint = "SHCreateItemFromParsingName", PreserveSig = false)]
    private static extern void SHCreateShellItemFromParsingName(
        [MarshalAs(UnmanagedType.LPWStr)] string path,
        IntPtr bindContext,
        [In] ref Guid riid,
        [MarshalAs(UnmanagedType.Interface)] out IShellItem item);

    [DllImport("shlwapi.dll", CharSet = CharSet.Unicode, PreserveSig = true)]
    private static extern int SHCreateStreamOnFileEx(
        string pszFile,
        uint grfMode,
        uint dwAttributes,
        bool fCreate,
        [MarshalAs(UnmanagedType.Interface)] object pstmTemplate,
        out IStream ppstm);

    [DllImport("gdi32.dll")]
    private static extern int GetObject(IntPtr hgdiobj, int cbBuffer, out BITMAP lpvObject);

    [DllImport("gdi32.dll", SetLastError = true)]
    private static extern int GetDIBits(
        IntPtr hdc,
        IntPtr hbm,
        uint uStartScan,
        uint cScanLines,
        [Out] byte[] lpvBits,
        ref BITMAPINFO lpbi,
        uint uUsage);

    [DllImport("gdi32.dll")]
    private static extern bool DeleteObject(IntPtr hObject);

    [DllImport("user32.dll")]
    private static extern IntPtr GetDC(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern int ReleaseDC(IntPtr hWnd, IntPtr hDC);

    private const uint BI_RGB = 0;
    private const uint DIB_RGB_COLORS = 0;

    public sealed class ProbeResult
    {
        public string Route { get; set; }
        public int Width { get; set; }
        public int Height { get; set; }
        public int BitsPerPixel { get; set; }
        public int VisiblePixels { get; set; }
        public int ContentWidth { get; set; }
        public int ContentHeight { get; set; }
        public ulong Hash { get; set; }
        public long ElapsedMs { get; set; }

        public string Summary()
        {
            return Route + " " + Width + "x" + Height + " " + BitsPerPixel + "bpp visible=" + VisiblePixels +
                " bounds=" + ContentWidth + "x" + ContentHeight + " hash=0x" + Hash.ToString("X16") +
                " elapsed=" + ElapsedMs + "ms";
        }
    }

    public static ProbeResult ProbeShell(string path, int size)
    {
        Guid iid = typeof(IShellItemImageFactory).GUID;
        IShellItemImageFactory factory;
        SHCreateItemFromParsingName(path, IntPtr.Zero, ref iid, out factory);

        IntPtr bitmap = IntPtr.Zero;
        try
        {
            var sw = Stopwatch.StartNew();
            factory.GetImage(
                new SIZE { cx = size, cy = size },
                SIIGBF.THUMBNAILONLY | SIIGBF.BIGGERSIZEOK,
                out bitmap);
            sw.Stop();
            if (bitmap == IntPtr.Zero)
            {
                throw new InvalidOperationException("Shell returned a null thumbnail bitmap.");
            }
            return ProbeOwnedBitmap(bitmap, "shell", sw.ElapsedMilliseconds);
        }
        finally
        {
            if (bitmap != IntPtr.Zero)
            {
                DeleteObject(bitmap);
            }
            if (factory != null)
            {
                Marshal.FinalReleaseComObject(factory);
            }
        }
    }

    public static ProbeResult ProbeShellForced(string path, int size)
    {
        const string localThumbnailCacheClsid = "50EF4544-AC9F-4A8E-B21B-8A26180DB13F";
        object cacheObject = null;
        IShellItem item = null;
        ISharedBitmap sharedBitmap = null;
        try
        {
            Guid iid = typeof(IShellItem).GUID;
            SHCreateShellItemFromParsingName(path, IntPtr.Zero, ref iid, out item);
            if (item == null)
            {
                throw new InvalidOperationException("SHCreateItemFromParsingName returned a null shell item.");
            }

            Type cacheType = Type.GetTypeFromCLSID(new Guid(localThumbnailCacheClsid), true);
            if (cacheType == null)
            {
                throw new InvalidOperationException("Local thumbnail cache COM type was not found.");
            }
            cacheObject = Activator.CreateInstance(cacheType);
            if (cacheObject == null)
            {
                throw new InvalidOperationException("Local thumbnail cache COM instance was not created.");
            }

            WTS_CACHEFLAGS cacheFlags;
            var sw = Stopwatch.StartNew();
            ((IThumbnailCache)cacheObject).GetThumbnail(
                item,
                (uint)size,
                WTS_FLAGS.WTS_FORCEEXTRACTION,
                out sharedBitmap,
                out cacheFlags,
                IntPtr.Zero);
            sw.Stop();
            if (sharedBitmap == null)
            {
                throw new InvalidOperationException("Forced shell extraction returned no shared bitmap.");
            }

            IntPtr bitmap;
            sharedBitmap.GetSharedBitmap(out bitmap);
            if (bitmap == IntPtr.Zero)
            {
                throw new InvalidOperationException("Forced shell extraction returned a null bitmap.");
            }
            return ProbeOwnedBitmap(bitmap, "shell-force", sw.ElapsedMilliseconds);
        }
        finally
        {
            if (sharedBitmap != null && Marshal.IsComObject(sharedBitmap))
            {
                Marshal.FinalReleaseComObject(sharedBitmap);
            }
            if (item != null && Marshal.IsComObject(item))
            {
                Marshal.FinalReleaseComObject(item);
            }
            if (cacheObject != null && Marshal.IsComObject(cacheObject))
            {
                Marshal.FinalReleaseComObject(cacheObject);
            }
        }
    }

    public static ProbeResult[] ProbeShellBurstBestEffort(string[] paths, int size)
    {
        var results = new ProbeResult[paths.Length];
        var options = new System.Threading.Tasks.ParallelOptions
        {
            MaxDegreeOfParallelism = Math.Min(12, Math.Max(1, paths.Length))
        };
        System.Threading.Tasks.Parallel.For(0, paths.Length, options, i =>
        {
            var sw = Stopwatch.StartNew();
            try
            {
                results[i] = ProbeShell(paths[i], size);
            }
            catch (Exception ex)
            {
                sw.Stop();
                results[i] = new ProbeResult
                {
                    Route = "shell-miss:" + ex.GetType().Name + ":0x" + ex.HResult.ToString("X8"),
                    Width = 0,
                    Height = 0,
                    BitsPerPixel = 0,
                    VisiblePixels = 0,
                    ContentWidth = 0,
                    ContentHeight = 0,
                    Hash = 0,
                    ElapsedMs = sw.ElapsedMilliseconds
                };
            }
        });
        return results;
    }

    public static ProbeResult ProbeDirect(string clsid, string path, int size)
    {
        object instance = null;
        IntPtr bitmap = IntPtr.Zero;
        try
        {
            Type type = Type.GetTypeFromCLSID(new Guid(clsid), true);
            if (type == null)
            {
                throw new InvalidOperationException("Type.GetTypeFromCLSID returned null.");
            }
            instance = Activator.CreateInstance(type);
            if (instance == null)
            {
                throw new InvalidOperationException("Activator.CreateInstance returned null.");
            }
            ((IInitializeWithFile)instance).Initialize(path, 0);
            WTS_ALPHATYPE alpha;
            var sw = Stopwatch.StartNew();
            ((IThumbnailProvider)instance).GetThumbnail((uint)size, out bitmap, out alpha);
            sw.Stop();
            if (bitmap == IntPtr.Zero)
            {
                throw new InvalidOperationException("Provider returned a null thumbnail bitmap.");
            }
            return ProbeOwnedBitmap(bitmap, "direct", sw.ElapsedMilliseconds);
        }
        finally
        {
            if (bitmap != IntPtr.Zero)
            {
                DeleteObject(bitmap);
            }
            if (instance != null && Marshal.IsComObject(instance))
            {
                Marshal.FinalReleaseComObject(instance);
            }
        }
    }

    public static ProbeResult ProbeDirectFromStream(string clsid, string path, int size)
    {
        object instance = null;
        IStream stream = null;
        IntPtr bitmap = IntPtr.Zero;
        try
        {
            Type type = Type.GetTypeFromCLSID(new Guid(clsid), true);
            if (type == null)
            {
                throw new InvalidOperationException("Type.GetTypeFromCLSID returned null.");
            }
            instance = Activator.CreateInstance(type);
            if (instance == null)
            {
                throw new InvalidOperationException("Activator.CreateInstance returned null.");
            }

            int hr = SHCreateStreamOnFileEx(path, 0x00000020, 0, false, null, out stream);
            if (hr < 0 || stream == null)
            {
                Marshal.ThrowExceptionForHR(hr);
            }

            ((IInitializeWithStream)instance).Initialize(stream, 0);
            WTS_ALPHATYPE alpha;
            var sw = Stopwatch.StartNew();
            ((IThumbnailProvider)instance).GetThumbnail((uint)size, out bitmap, out alpha);
            sw.Stop();
            if (bitmap == IntPtr.Zero)
            {
                throw new InvalidOperationException("Stream-initialized provider returned a null thumbnail bitmap.");
            }
            return ProbeOwnedBitmap(bitmap, "stream", sw.ElapsedMilliseconds);
        }
        finally
        {
            if (bitmap != IntPtr.Zero)
            {
                DeleteObject(bitmap);
            }
            if (stream != null)
            {
                Marshal.ReleaseComObject(stream);
            }
            if (instance != null && Marshal.IsComObject(instance))
            {
                Marshal.FinalReleaseComObject(instance);
            }
        }
    }

    public static ProbeResult ProbeDirectFromStreamAtOffset(string clsid, string path, int size, long offset)
    {
        object instance = null;
        IStream stream = null;
        IntPtr bitmap = IntPtr.Zero;
        try
        {
            Type type = Type.GetTypeFromCLSID(new Guid(clsid), true);
            if (type == null)
            {
                throw new InvalidOperationException("Type.GetTypeFromCLSID returned null.");
            }
            instance = Activator.CreateInstance(type);
            if (instance == null)
            {
                throw new InvalidOperationException("Activator.CreateInstance returned null.");
            }

            int hr = SHCreateStreamOnFileEx(path, 0x00000020, 0, false, null, out stream);
            if (hr < 0 || stream == null)
            {
                Marshal.ThrowExceptionForHR(hr);
            }

            stream.Seek(offset, 0, IntPtr.Zero);
            ((IInitializeWithStream)instance).Initialize(stream, 0);
            WTS_ALPHATYPE alpha;
            var sw = Stopwatch.StartNew();
            ((IThumbnailProvider)instance).GetThumbnail((uint)size, out bitmap, out alpha);
            sw.Stop();
            if (bitmap == IntPtr.Zero)
            {
                throw new InvalidOperationException("Offset stream-initialized provider returned a null thumbnail bitmap.");
            }
            return ProbeOwnedBitmap(bitmap, "stream-offset", sw.ElapsedMilliseconds);
        }
        finally
        {
            if (bitmap != IntPtr.Zero)
            {
                DeleteObject(bitmap);
            }
            if (stream != null)
            {
                Marshal.ReleaseComObject(stream);
            }
            if (instance != null && Marshal.IsComObject(instance))
            {
                Marshal.FinalReleaseComObject(instance);
            }
        }
    }

    public static ProbeResult ProbeDirectFromItem(string clsid, string path, int size)
    {
        object instance = null;
        IShellItem item = null;
        IntPtr bitmap = IntPtr.Zero;
        try
        {
            Type type = Type.GetTypeFromCLSID(new Guid(clsid), true);
            if (type == null)
            {
                throw new InvalidOperationException("Type.GetTypeFromCLSID returned null.");
            }
            instance = Activator.CreateInstance(type);
            if (instance == null)
            {
                throw new InvalidOperationException("Activator.CreateInstance returned null.");
            }

            Guid iid = typeof(IShellItem).GUID;
            SHCreateShellItemFromParsingName(path, IntPtr.Zero, ref iid, out item);
            if (item == null)
            {
                throw new InvalidOperationException("SHCreateItemFromParsingName returned a null shell item.");
            }

            ((IInitializeWithItem)instance).Initialize(item, 0);
            WTS_ALPHATYPE alpha;
            var sw = Stopwatch.StartNew();
            ((IThumbnailProvider)instance).GetThumbnail((uint)size, out bitmap, out alpha);
            sw.Stop();
            if (bitmap == IntPtr.Zero)
            {
                throw new InvalidOperationException("Item-initialized provider returned a null thumbnail bitmap.");
            }
            return ProbeOwnedBitmap(bitmap, "item", sw.ElapsedMilliseconds);
        }
        finally
        {
            if (bitmap != IntPtr.Zero)
            {
                DeleteObject(bitmap);
            }
            if (item != null && Marshal.IsComObject(item))
            {
                Marshal.FinalReleaseComObject(item);
            }
            if (instance != null && Marshal.IsComObject(instance))
            {
                Marshal.FinalReleaseComObject(instance);
            }
        }
    }

    public static int HammingDistance(ulong left, ulong right)
    {
        ulong value = left ^ right;
        int count = 0;
        while (value != 0)
        {
            value &= value - 1;
            count++;
        }
        return count;
    }

    private static ProbeResult ProbeOwnedBitmap(IntPtr bitmap, string route, long elapsedMs)
    {
        BITMAP info;
        int bytes = GetObject(bitmap, Marshal.SizeOf<BITMAP>(), out info);
        if (bytes == 0 || info.bmWidth <= 0 || info.bmHeight <= 0)
        {
            throw new InvalidOperationException("Bitmap handle did not expose a valid surface.");
        }

        byte[] pixels = ReadPixels(bitmap, info.bmWidth, info.bmHeight);
        return Analyze(route, elapsedMs, pixels, info.bmWidth, info.bmHeight, info.bmBitsPixel);
    }

    private static byte[] ReadPixels(IntPtr bitmap, int width, int height)
    {
        var bmi = new BITMAPINFO
        {
            bmiHeader = new BITMAPINFOHEADER
            {
                biSize = (uint)Marshal.SizeOf<BITMAPINFOHEADER>(),
                biWidth = width,
                biHeight = -height,
                biPlanes = 1,
                biBitCount = 32,
                biCompression = BI_RGB,
                biSizeImage = (uint)(width * height * 4)
            }
        };

        byte[] pixels = new byte[width * height * 4];
        IntPtr hdc = GetDC(IntPtr.Zero);
        if (hdc == IntPtr.Zero)
        {
            throw new InvalidOperationException("GetDC returned a null HDC.");
        }

        try
        {
            int scanLines = GetDIBits(hdc, bitmap, 0, (uint)height, pixels, ref bmi, DIB_RGB_COLORS);
            if (scanLines == 0)
            {
                throw new InvalidOperationException("GetDIBits failed for thumbnail bitmap.");
            }
        }
        finally
        {
            ReleaseDC(IntPtr.Zero, hdc);
        }

        return pixels;
    }

    private static ProbeResult Analyze(string route, long elapsedMs, byte[] pixels, int width, int height, int bitsPerPixel)
    {
        var background = EstimateBackground(pixels, width, height);
        const int diffThreshold = 44;

        int visiblePixels = 0;
        int minX = width;
        int minY = height;
        int maxX = -1;
        int maxY = -1;

        for (int y = 0; y < height; y++)
        {
            for (int x = 0; x < width; x++)
            {
                int offset = ((y * width) + x) * 4;
                int diff =
                    Math.Abs(pixels[offset] - background[0]) +
                    Math.Abs(pixels[offset + 1] - background[1]) +
                    Math.Abs(pixels[offset + 2] - background[2]) +
                    Math.Abs(pixels[offset + 3] - background[3]);
                if (diff <= diffThreshold)
                {
                    continue;
                }
                visiblePixels++;
                if (x < minX) minX = x;
                if (y < minY) minY = y;
                if (x > maxX) maxX = x;
                if (y > maxY) maxY = y;
            }
        }

        int contentWidth = visiblePixels == 0 ? 0 : (maxX - minX + 1);
        int contentHeight = visiblePixels == 0 ? 0 : (maxY - minY + 1);
        ulong hash = ComputeDifferenceHash(pixels, width, height, background);

        return new ProbeResult
        {
            Route = route,
            Width = width,
            Height = height,
            BitsPerPixel = bitsPerPixel,
            VisiblePixels = visiblePixels,
            ContentWidth = contentWidth,
            ContentHeight = contentHeight,
            Hash = hash,
            ElapsedMs = elapsedMs
        };
    }

    private static byte[] EstimateBackground(byte[] pixels, int width, int height)
    {
        long blue = 0;
        long green = 0;
        long red = 0;
        long alpha = 0;
        int count = 0;

        int[,] corners = new int[,]
        {
            { 0, 0 },
            { width - 1, 0 },
            { 0, height - 1 },
            { width - 1, height - 1 }
        };

        for (int corner = 0; corner < corners.GetLength(0); corner++)
        {
            int baseX = corners[corner, 0];
            int baseY = corners[corner, 1];
            for (int dy = 0; dy < 2; dy++)
            {
                for (int dx = 0; dx < 2; dx++)
                {
                    int x = Math.Max(0, Math.Min(width - 1, baseX + (baseX == 0 ? dx : -dx)));
                    int y = Math.Max(0, Math.Min(height - 1, baseY + (baseY == 0 ? dy : -dy)));
                    int offset = ((y * width) + x) * 4;
                    blue += pixels[offset];
                    green += pixels[offset + 1];
                    red += pixels[offset + 2];
                    alpha += pixels[offset + 3];
                    count++;
                }
            }
        }

        return new[]
        {
            (byte)(blue / count),
            (byte)(green / count),
            (byte)(red / count),
            (byte)(alpha / count)
        };
    }

    private static ulong ComputeDifferenceHash(byte[] pixels, int width, int height, byte[] background)
    {
        const int sampleWidth = 9;
        const int sampleHeight = 8;
        byte[] samples = new byte[sampleWidth * sampleHeight];

        for (int y = 0; y < sampleHeight; y++)
        {
            int sourceY = sampleHeight == 1 ? 0 : y * (height - 1) / (sampleHeight - 1);
            for (int x = 0; x < sampleWidth; x++)
            {
                int sourceX = sampleWidth == 1 ? 0 : x * (width - 1) / (sampleWidth - 1);
                int offset = ((sourceY * width) + sourceX) * 4;
                int diff =
                    Math.Abs(pixels[offset] - background[0]) +
                    Math.Abs(pixels[offset + 1] - background[1]) +
                    Math.Abs(pixels[offset + 2] - background[2]) +
                    Math.Abs(pixels[offset + 3] - background[3]);
                samples[(y * sampleWidth) + x] = (byte)Math.Min(255, diff / 2);
            }
        }

        ulong hash = 0;
        int bitIndex = 0;
        for (int y = 0; y < sampleHeight; y++)
        {
            int row = y * sampleWidth;
            for (int x = 0; x < sampleWidth - 1; x++)
            {
                if (samples[row + x] <= samples[row + x + 1])
                {
                    hash |= 1UL << bitIndex;
                }
                bitIndex++;
            }
        }
        return hash;
    }
}
