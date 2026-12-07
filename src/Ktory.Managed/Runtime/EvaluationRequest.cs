using System;
using System.Collections.Generic;

namespace Ktory.Core.Runtime
{
    public enum UnknownConditionMode { AskHost, TreatUnknownAsTrue, TreatUnknownAsFalse }

    public sealed class EvaluationRequest
    {
        public long RequestId { get; }
        public string SessionId { get; }
        public string Expression { get; }
        public int LineNumber { get; }
        public int ColumnNumber { get; }

        internal EvaluationRequest(long requestId, string sessionId, string expression, int line, int column)
        {
            RequestId = requestId;
            SessionId = sessionId;
            Expression = expression;
            LineNumber = line;
            ColumnNumber = column;
        }
    }
}
