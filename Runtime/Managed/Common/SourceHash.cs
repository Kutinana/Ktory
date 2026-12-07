using System;
using System.Security.Cryptography;
using System.Text;

namespace Ktory.Core.Common
{
    internal static class SourceHash
    {
        internal static string Fingerprint(string text)
        {
            using var sha = SHA256.Create();
            return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(text))).Replace("-", "").ToLowerInvariant();
        }
    }
}
