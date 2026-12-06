internal static class Assert
{
    // The linked replay reports unexpected errors here for comparison by the Rust driver.
    internal static string? Failure { get; set; }

    internal static void True(bool condition, string message)
    {
        if (!condition)
            Failure = message;
    }
}
