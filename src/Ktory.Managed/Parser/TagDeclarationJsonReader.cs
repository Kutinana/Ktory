using System;
using System.Collections.Generic;
using System.Text;

namespace Ktory.Core.Parser
{
    // Keeps property order and duplicate keys so declaration errors can point to the second name.
    internal sealed class TagDeclarationJsonReader
    {
        internal readonly struct Position
        {
            public int Line { get; }
            public int Column { get; }

            public Position(int line, int column) { Line = line; Column = column; }

            public KtoryDiagnostic Error(string code, string message) =>
                new KtoryDiagnostic(KtoryDiagnosticSeverity.Error, code, message, Line, Column, Line, Column + 1);
        }

        internal sealed class Value
        {
            public Position Position { get; }
            public object? Data { get; }
            public string? NumberText { get; }

            public Value(Position position, object? data, string? numberText = null)
            { Position = position; Data = data; NumberText = numberText; }
        }

        internal sealed class SyntaxException : Exception
        {
            public Position Position { get; }

            public SyntaxException(Position position, string message) : base(message) => Position = position;
        }

        private readonly string _json;
        private int _offset;
        private int _line = 1;
        private int _lineStart;
        private char Current => _offset < _json.Length ? _json[_offset] : '\0';
        private Position Location => new Position(_line, _offset - _lineStart + 1);

        public TagDeclarationJsonReader(string json) => _json = json;

        public Value Read()
        {
            var value = ReadValue(0);
            SkipWhitespace();
            if (_offset != _json.Length) throw Error("Remove extra content after the JSON value.");
            return value;
        }

        private Value ReadValue(int depth)
        {
            SkipWhitespace();
            if (depth > 32) throw Error("Reduce the nesting depth of the JSON value.");
            var position = Location;
            switch (Current)
            {
                case '{': return new Value(position, ReadObject(depth));
                case '[': return new Value(position, ReadArray(depth));
                case '"': return new Value(position, ReadString());
                case 't': ReadLiteral("true"); return new Value(position, true);
                case 'f': ReadLiteral("false"); return new Value(position, false);
                case 'n': ReadLiteral("null"); return new Value(position, null);
                default:
                    if (Current != '-' && !IsDigit(Current)) throw Error("Expected a JSON value.");
                    int start = _offset;
                    ReadNumber();
                    return new Value(position, null, _json.Substring(start, _offset - start));
            }
        }

        private List<(string Name, Position Position, Value Value)> ReadObject(int depth)
        {
            _offset++; // {
            var properties = new List<(string, Position, Value)>();
            SkipWhitespace();
            if (Consume('}')) return properties;

            do
            {
                SkipWhitespace();
                var position = Location;
                var name = ReadString();
                SkipWhitespace();
                if (!Consume(':')) throw Error("Expected ':' after the JSON property name.");
                properties.Add((name, position, ReadValue(depth + 1)));
                SkipWhitespace();
                if (Consume('}')) return properties;
            } while (Consume(','));

            throw Error("Expected ',' between JSON properties or '}' to close the object.");
        }

        private List<Value> ReadArray(int depth)
        {
            _offset++; // [
            var items = new List<Value>();
            SkipWhitespace();
            if (Consume(']')) return items;

            do
            {
                items.Add(ReadValue(depth + 1));
                SkipWhitespace();
                if (Consume(']')) return items;
            } while (Consume(','));

            throw Error("Expected ',' between JSON items or ']' to close the array.");
        }

        private string ReadString()
        {
            if (!Consume('"')) throw Error("Expected a double-quoted JSON string.");
            var text = new StringBuilder();
            while (_offset < _json.Length)
            {
                char c = Current;
                if (Consume('"')) return text.ToString();
                if (c < ' ') throw Error("Escape control characters inside JSON strings.");
                _offset++;
                if (c != '\\')
                {
                    text.Append(c);
                    continue;
                }

                switch (Current)
                {
                    case '"': text.Append('"'); break;
                    case '\\': text.Append('\\'); break;
                    case '/': text.Append('/'); break;
                    case 'b': text.Append('\b'); break;
                    case 'f': text.Append('\f'); break;
                    case 'n': text.Append('\n'); break;
                    case 'r': text.Append('\r'); break;
                    case 't': text.Append('\t'); break;
                    case 'u':
                        _offset++;
                        text.Append(ReadUnicodeEscape());
                        continue;
                    default: throw Error("Use a valid JSON escape sequence after '\\'.");
                }
                _offset++;
            }
            throw Error("Close the JSON string with a double quote.");
        }

        private char ReadUnicodeEscape()
        {
            int value = 0;
            for (int i = 0; i < 4; i++)
            {
                char digit = Current;
                int hex = digit switch
                {
                    >= '0' and <= '9' => digit - '0',
                    >= 'a' and <= 'f' => digit - 'a' + 10,
                    >= 'A' and <= 'F' => digit - 'A' + 10,
                    _ => throw Error("Use four hexadecimal digits after '\\u'.")
                };
                value = value * 16 + hex;
                _offset++;
            }
            return (char)value;
        }

        private void ReadNumber()
        {
            Consume('-');
            if (!Consume('0')) ReadDigits();
            if (Consume('.')) ReadDigits();
            if (Consume('e') || Consume('E'))
            {
                if (!Consume('+')) Consume('-');
                ReadDigits();
            }
        }

        private void ReadDigits()
        {
            if (!IsDigit(Current)) throw Error("Expected a digit in the JSON number.");
            do { _offset++; } while (IsDigit(Current));
        }

        private static bool IsDigit(char c) => c >= '0' && c <= '9';

        private void ReadLiteral(string literal)
        {
            foreach (char c in literal)
                if (!Consume(c)) throw Error($"Write '{literal}' in full.");
        }

        private void SkipWhitespace()
        {
            while (true)
            {
                if (Consume(' ') || Consume('\t')) continue;
                if (Consume('\r')) Consume('\n');
                else if (!Consume('\n')) return;
                _line++;
                _lineStart = _offset;
            }
        }

        private bool Consume(char c)
        {
            if (Current != c) return false;
            _offset++;
            return true;
        }

        private SyntaxException Error(string message) => new SyntaxException(Location, message);
    }
}
